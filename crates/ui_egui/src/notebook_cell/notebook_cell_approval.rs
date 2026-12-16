use crate::agent_chat::PermitCallBudget;
use crate::agent_chat::PermitDraft;
use crate::agent_chat::PermitScope;
use crate::reflected_value_editor::ReflectedValueEditor;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentShellStage;
use eframe::egui::Ui;
use eyre::Result;
use jiff::Timestamp;

/// Pending grants for one manual play. A request can also come from a suspended row.
pub(crate) struct NotebookCellApproval {
    pub stages: Vec<(OperationAuthorizationDecisionRequest, String, PermitDraft)>,
    pub scope_context: OperationAuthorizationScopeContext,
    pub also_grant_agent: bool,
    pub advance_after_approval: bool,
    pub reason: Option<String>,
    pub force_ask: bool,
}

impl NotebookCellApproval {
    pub fn new(
        stages: Vec<AgentShellStage>,
        caller: &CallerPrincipal,
        advance_after_approval: bool,
        reason: Option<String>,
        scope_context: OperationAuthorizationScopeContext,
        force_ask: bool,
    ) -> Self {
        let stages = stages
            .into_iter()
            .map(|stage| {
                let mut request = stage.to_decision_request(caller.origin(), scope_context.clone());
                request.caller = Some(caller.clone());
                let draft = PermitDraft::for_cell(&request);
                (request, stage.invocation, draft)
            })
            .collect();
        Self {
            stages,
            scope_context,
            also_grant_agent: false,
            advance_after_approval,
            reason,
            force_ask,
        }
    }

    pub fn runtime(
        request: OperationAuthorizationDecisionRequest,
        reason: Option<String>,
        force_ask: bool,
    ) -> Self {
        let scope_context = request.scope_context.clone();
        let draft = PermitDraft::for_cell(&request);
        let invocation = request.operation.clone();
        Self {
            stages: vec![(request, invocation, draft)],
            scope_context,
            also_grant_agent: false,
            advance_after_approval: false,
            reason,
            force_ask,
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(reason) = &self.reason {
            ui.weak(reason);
        }
        for (index, (request, invocation, draft)) in self.stages.iter_mut().enumerate() {
            ui.push_id(("permit", &self.scope_context.cell_run_id, index), |ui| {
                ui.monospace(invocation.as_str());
                if let Some(arguments) = &request.canonical_arguments {
                    ui.collapsing("Resolved arguments", |ui| {
                        ui.monospace(
                            facet_json::to_string_pretty(arguments.as_value()).unwrap_or_else(
                                |error| format!("Cannot display arguments · {error}"),
                            ),
                        );
                    });
                }
                if self.force_ask {
                    ui.weak("Always ask requires a separate approval for every call.");
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label("Presets");
                    if ui.button("One call").clicked() {
                        *draft = PermitDraft::for_cell(request);
                    }
                    if ui.button("This run").clicked() {
                        *draft = PermitDraft::for_cell(request);
                        draft.call_budget = PermitCallBudget::Unlimited;
                    }
                    if ui.button("This cell").clicked() {
                        *draft = PermitDraft::for_cell(request);
                        draft.scope = PermitScope::Cell;
                        draft.call_budget = PermitCallBudget::Unlimited;
                    }
                });
                PermitDraft::configure_editor(
                    ReflectedValueEditor::new().with_id_salt(("permit", index)),
                    &request.scope_context,
                    request.canonical_arguments.as_ref(),
                )
                .show_grid(ui, ("permit", index), "Grant", draft);
            });
        }
        if self
            .stages
            .iter()
            .all(|(_, _, draft)| draft.scope != PermitScope::CellRun)
        {
            ui.checkbox(
                &mut self.also_grant_agent,
                "Also grant these permissions to agents",
            );
        } else {
            self.also_grant_agent = false;
        }
    }

    pub fn record_grants(&self, decision_log: &OperationAuthorizationDecisionLog) -> Result<()> {
        let now = Timestamp::now();
        let mut permits = Vec::new();
        for (request, _, draft) in &self.stages {
            permits.push((request.clone(), draft.build_for_request(request, now)?));
            if self.also_grant_agent {
                let mut agent_request = request.clone();
                agent_request.origin = ExecutionOrigin::Agent;
                agent_request.caller = Some(CallerPrincipal::from_scope(
                    agent_request.origin,
                    &agent_request.scope_context,
                ));
                let permit = draft.build_for_request(&agent_request, now)?;
                permits.push((agent_request, permit));
            }
        }
        for (request, permit) in permits {
            decision_log.record_decision_for_request(
                &request,
                OperationAuthorizationDecisionResponse::permit(permit),
            )?;
        }
        Ok(())
    }
}
