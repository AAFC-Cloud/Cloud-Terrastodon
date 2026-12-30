use super::notebook_cell_permissions::NotebookCellPermissions;
use super::notebook_review_outcome::NotebookReviewOutcome;
use crate::action_subspace_view::show_action_subspace;
use crate::authorization_draft::AuthorizationDraft;
use crate::authorization_review::AuthorizationReview;
use crate::operation_review_card::show_operation_review_card;
use crate::portal_tab_open::PortalTabOpen;
use crate::review_response_draft_editor::ReviewResponseDraftEditor as Editor;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationScope as Scope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::ReviewResponseDraft;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::ReviewSubmission;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Ui;
use eyre::Result;

/// Pending grants for one manual play. A request can also come from a suspended row.
pub(crate) struct NotebookCellApproval {
    submission: ReviewSubmission,
    pub rule_store: Option<AgentApprovalStore>,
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
    pub permissions: NotebookCellPermissions,
    pub denied: Option<String>,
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
            submission: ReviewSubmission::notebook(),
            rule_store: None,
            stages,
            scope_context,
            also_grant_agent: false,
            advance_after_approval,
            reason,
            force_ask,
            permissions: NotebookCellPermissions::default(),
            denied: None,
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
            submission: ReviewSubmission::notebook(),
            rule_store: None,
            stages: vec![(request, invocation, draft)],
            scope_context,
            also_grant_agent: false,
            advance_after_approval: false,
            reason,
            force_ask,
            permissions: NotebookCellPermissions::default(),
            denied: None,
        }
    }

    pub fn attach_profile(&mut self, profile: CommandProfileId, store: AgentApprovalStore) {
        self.submission = self.submission.retry().in_profile(profile);
        self.rule_store = Some(store);
    }

    pub fn show_review(
        &mut self,
        ui: &mut Ui,
        executor: &CloudTerrastodonExecutor,
        human_profile: &CommandProfileId,
        demo_mode: bool,
        navigation: &mut Option<PortalTabOpen>,
    ) -> bool {
        if demo_mode {
            return self.show(ui);
        }
        let (store, profile) = if let Some(store) = &self.rule_store {
            (store.clone(), self.submission.profile().clone())
        } else {
            (
                AgentApprovalStore::for_demo_scope(
                    executor.account_scope().map(|s| s.account_id()),
                ),
                human_profile.clone(),
            )
        };
        self.show_with_inspection(ui, |ui, request, editor| {
            *navigation = AuthorizationReview::inline(
                ui,
                &store,
                &profile,
                &cloud_terrastodon_execution::AuthorizationDecisionRequest::execution(
                    request.clone(),
                ),
                AuthorizationDraft::Execution(Box::new(editor.draft())),
                executor.cancellation(),
            )
            .or(navigation.take());
        })
    }

    pub fn show(&mut self, ui: &mut Ui) -> bool {
        self.show_with_inspection(ui, |_, _, _| {})
    }

    fn show_with_inspection(
        &mut self,
        ui: &mut Ui,
        mut inspect: impl FnMut(&mut Ui, &OperationAuthorizationDecisionRequest, &Editor),
    ) -> bool {
        let mut valid = true;
        if let Some(reason) = &self.reason {
            ui.weak(reason);
        }
        let stage_count = self.stages.len();
        for (index, (request, invocation, draft)) in self.stages.iter_mut().enumerate() {
            if index > 0 {
                ui.add_space(6.0);
            }
            ui.push_id(("permit", &self.scope_context.cell_run_id, index), |ui| {
                let command = if request.has_hidden_inputs() {
                    request.operation.as_str()
                } else {
                    invocation.as_str()
                };
                let badge = match (stage_count > 1, request.origin == ExecutionOrigin::Agent) {
                    (true, true) => Some(format!("{} of {stage_count} · Run as agent", index + 1)),
                    (true, false) => Some(format!("{} of {stage_count}", index + 1)),
                    (false, true) => Some("Run as agent".to_owned()),
                    (false, false) => None,
                };
                show_operation_review_card(ui, command, badge.as_deref(), |ui| {
                    if let Some(snapshot) = &request.subspace_snapshot
                        && !snapshot.children.is_empty()
                    {
                        show_action_subspace(ui, snapshot);
                    }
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
                        Ok(editor) => {
                            valid &= editor.show(ui, request, self.force_ask);
                            inspect(ui, request, editor);
                        }
                        Err(error) => {
                            valid = false;
                            ui.label(format!("{error:#}"));
                        }
                    }
                });
            });
        }
        if self.stages.iter().all(|(_, _, d)| {
            d.as_ref().is_ok_and(|e| {
                e.is_permit && matches!(e.permit.scope, Scope::Notebook { .. } | Scope::Cell { .. })
            })
        }) && self
            .stages
            .iter()
            .all(|(request, _, _)| request.origin == ExecutionOrigin::User)
        {
            ui.add(ShellCheckbox::new(
                &mut self.also_grant_agent,
                "Also grant these permissions to agents",
            ));
        } else {
            self.also_grant_agent = false;
        }
        Editor::submit(ui, valid)
    }
    pub fn denies(&self) -> bool {
        self.stages
            .iter()
            .any(|(_, _, e)| e.as_ref().is_ok_and(|e| !e.is_permit))
    }
    pub fn submit(&self, log: &OperationAuthorizationDecisionLog) -> Result<NotebookReviewOutcome> {
        let mut submission = self.submission.retry();
        for (index, (request, _, editor)) in self.stages.iter().enumerate() {
            let editor = editor.as_ref().map_err(|error| eyre::eyre!("{error:#}"))?;
            submission.answer(
                index,
                request,
                editor.draft(),
                vec![],
                editor.saved_denial(request)?,
            )?;
            if self.also_grant_agent
                && !self.denies()
                && let ReviewResponseDraft::Permit(mut draft) = editor.draft()
            {
                let mut agent = request.clone();
                agent.origin = ExecutionOrigin::Agent;
                agent.caller = Some(
                    cloud_terrastodon_shell::ShellRunAs::Agent.caller(&request.effective_caller()),
                );
                match &mut draft.scope {
                    Scope::Cell { origin, .. } | Scope::Notebook { origin, .. } => {
                        *origin = agent.origin
                    }
                    _ => {
                        eyre::bail!("Expected notebook or cell scope");
                    }
                }
                submission.answer(
                    index,
                    &agent,
                    ReviewResponseDraft::Permit(draft),
                    vec![],
                    None,
                )?;
            }
        }
        let denial = submission.denial();
        submission.submit(log, self.rule_store.as_ref())?;
        Ok(match denial {
            Some((details, continuation)) => NotebookReviewOutcome::Denied {
                details: Box::new(details),
                continuation,
            },
            None => NotebookReviewOutcome::Granted,
        })
    }
}
#[test]
fn mirrored_notebook_permission_covers_both_origins() -> Result<()> {
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    let context = OperationAuthorizationScopeContext::default()
        .with_notebook_id("book")
        .with_cell_id("cell")
        .with_new_cell_run("digest".into());
    let stages = "echo hello"
        .parse::<CloudTerrastodonShellExpression>()?
        .review_read_only()?;
    let mut dialog =
        NotebookCellApproval::new(stages, &CallerPrincipal::Human, false, None, context, false);
    let editor = dialog.stages[0].2.as_mut().unwrap();
    editor.is_permit = true;
    editor.permit.scope = Scope::Notebook {
        notebook_id: "book".into(),
        origin: ExecutionOrigin::User,
    };
    dialog.also_grant_agent = true;
    let log = OperationAuthorizationDecisionLog::in_memory();
    dialog.submit(&log)?;
    for origin in [ExecutionOrigin::User, ExecutionOrigin::Agent] {
        let mut request = dialog.stages[0].0.clone();
        request.origin = origin;
        request.caller = None;
        assert!(matches!(
            log.inspect_at(&request, jiff::Timestamp::now())?,
            cloud_terrastodon_execution::OperationAuthorizationDecision::Permit(_)
        ));
    }
    Ok(())
}
