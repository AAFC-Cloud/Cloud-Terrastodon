use crate::review_response_draft_editor::ReviewResponseDraftEditor as Editor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::{
    CallerPrincipal, OperationAuthorizationScope as Scope, ReviewResponseDraft,
};
use cloud_terrastodon_shell::AgentShellStage;
use eframe::egui::Ui;
use eyre::Result;
use jiff::Timestamp;

/// Pending grants for one manual play. A request can also come from a suspended row.
pub(crate) struct NotebookCellApproval {
    pub stages: Vec<(
        OperationAuthorizationDecisionRequest,
        String,
        Result<Editor>,
    )>,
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
                let draft = Editor::new(&request);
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
        let draft = Editor::new(&request);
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

    pub fn show(&mut self, ui: &mut Ui) -> Option<bool> {
        let mut valid = true;
        if let Some(reason) = &self.reason {
            ui.weak(reason);
        }
        for (index, (request, invocation, draft)) in self.stages.iter_mut().enumerate() {
            ui.push_id(("permit", &self.scope_context.cell_run_id, index), |ui| {
                ui.monospace(invocation.as_str());
                if !request.has_hidden_inputs()
                    && let Some(arguments) = &request.canonical_arguments
                {
                    ui.collapsing("Resolved arguments", |ui| {
                        ui.monospace(
                            facet_json::to_string_pretty(arguments.as_value()).unwrap_or_else(
                                |error| format!("Cannot display arguments · {error}"),
                            ),
                        );
                    });
                }
                match draft {
                    Ok(editor) => valid &= editor.show(ui, request, self.force_ask),
                    Err(error) => {
                        valid = false;
                        ui.label(error.to_string());
                    }
                }
            });
        }
        if self.stages.iter().all(|(_, _, d)| {
            d.as_ref().is_ok_and(|e| {
                e.is_permit && !matches!(e.permit.scope, Scope::CellRun { .. } | Scope::ToolCall(_))
            })
        }) {
            ui.checkbox(
                &mut self.also_grant_agent,
                "Also grant these permissions to agents",
            );
        } else {
            self.also_grant_agent = false;
        }
        let (once, submit) = Editor::buttons(ui, valid);
        if once {
            self.also_grant_agent = false;
            for (req, _, editor) in &mut self.stages {
                *editor = Editor::new(req);
            }
        }
        submit.then(|| {
            self.stages
                .iter()
                .all(|(_, _, e)| e.as_ref().is_ok_and(|e| e.is_permit))
        })
    }
    pub fn record_grants(&self, log: &OperationAuthorizationDecisionLog) -> Result<()> {
        let now = Timestamp::now();
        let denying = self
            .stages
            .iter()
            .any(|(_, _, e)| e.as_ref().is_ok_and(|e| !e.is_permit));
        for (request, _, editor) in &self.stages {
            let editor = editor.as_ref().map_err(|e| eyre::eyre!("{e}"))?;
            match editor.draft() {
                ReviewResponseDraft::Deny(d) => log.record_decision_for_request(
                    request,
                    OperationAuthorizationDecisionResponse::Deny(d.into_deny_details(request, now)),
                )?,
                ReviewResponseDraft::Permit(p) if !denying => {
                    let mut permit = p.into_permit_details(request, now)?;
                    log.record_decision_for_request(
                        request,
                        OperationAuthorizationDecisionResponse::permit(permit.clone()),
                    )?;
                    if self.also_grant_agent {
                        let mut agent = request.clone();
                        agent.origin = ExecutionOrigin::Agent;
                        agent.caller = Some(CallerPrincipal::from_scope(
                            agent.origin,
                            &agent.scope_context,
                        ));
                        match &mut permit.scope {
                            Scope::Cell { origin, .. } | Scope::Notebook { origin, .. } => {
                                *origin = agent.origin
                            }
                            _ => {
                                eyre::bail!("Expected notebook or cell scope");
                            }
                        }
                        permit.permit_id=cloud_terrastodon_execution::OperationAuthorizationPermitDetails::new_permit_id();
                        log.record_decision_for_request(
                            &agent,
                            OperationAuthorizationDecisionResponse::permit(permit),
                        )?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
