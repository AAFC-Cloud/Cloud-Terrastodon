use super::agent_chat_permit_draft::AgentChatPermitDraft;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use crate::capture_gui_failure::capture_gui_failure;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Ui;
use jiff::Timestamp;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::escape_display;

/// One stage approved once whose permit-more-than-once decision was deferred until results arrive.
pub(super) struct AgentChatDeferredPermitStage {
    pub stage: AgentShellStage,
    draft: AgentChatPermitDraft,
    /// `None` = undecided, `Some(None)` = keep as once, `Some(Some(p))` = promote with `p`.
    decision: Option<Option<AgentChatPipelinePermission>>,
    rule_error: Option<DiagnosticReport>,
}

impl AgentChatDeferredPermitStage {
    pub(super) fn new(
        stage: AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Self {
        Self {
            stage,
            draft: AgentChatPermitDraft::for_context(scope_context),
            decision: None,
            rule_error: None,
        }
    }

    pub(super) fn is_decided(&self) -> bool {
        self.decision.is_some()
    }

    pub(super) fn take_promotion(&mut self) -> Option<(String, AgentChatPipelinePermission)> {
        let permission = self.decision.take().flatten()?;
        Some((self.stage.invocation.clone(), permission))
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        awaiting_output_disclosure: bool,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Option<AgentChatRuleRefinement> {
        AgentChatTerminalStyle::show_command_line(ui, &self.stage.invocation);
        let mut refinement = None;

        if awaiting_output_disclosure {
            if let Some(Some(permission)) = &self.decision {
                let preview = permission_preview(permission);
                let mut reset = false;
                ui.horizontal_wrapped(|ui| {
                    ui.weak(escape_display(&preview));
                    if ui.button("Keep as once").clicked() {
                        reset = true;
                    }
                });
                if reset {
                    self.decision = None;
                }
            } else {
                if offer_scoped_permits {
                    self.draft
                        .show_options(ui, &self.stage.operation_name, scope_context);
                }
                ui.horizontal_wrapped(|ui| {
                    self.show_promotion_buttons(
                        ui,
                        offer_scoped_permits,
                        scope_context,
                        &mut refinement,
                    );
                });
            }
        } else if let Some(choice) = &self.decision {
            match choice {
                None => {
                    ui.weak("Kept as once");
                }
                Some(permission) => {
                    ui.weak(escape_display(&permission_preview(permission)));
                }
            }
        } else {
            if offer_scoped_permits {
                self.draft
                    .show_options(ui, &self.stage.operation_name, scope_context);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Keep as once").clicked() {
                    self.decision = Some(None);
                    self.rule_error = None;
                }
                self.show_promotion_buttons(
                    ui,
                    offer_scoped_permits,
                    scope_context,
                    &mut refinement,
                );
            });
        }

        if let Some(error) = &self.rule_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("{:#}", error.report));
        }
        refinement
    }

    fn show_promotion_buttons(
        &mut self,
        ui: &mut Ui,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        refinement: &mut Option<AgentChatRuleRefinement>,
    ) {
        if offer_scoped_permits
            && ui
                .button(format!(
                    "Grant permit ({}, {})",
                    self.draft.scope.label(),
                    AgentChatPermitDraft::timespan_label(self.draft.timespan_step)
                ))
                .on_hover_text(
                    "Record a scoped permit in the decision log using the selected options.",
                )
                .clicked()
        {
            match self
                .draft
                .build_permit(&self.stage, scope_context, Timestamp::now())
            {
                Ok(permit) => {
                    self.decision = Some(Some(AgentChatPipelinePermission::RecordPermit(
                        Box::new(permit),
                    )));
                    self.rule_error = None;
                }
                Err(error) => {
                    self.rule_error = Some(capture_gui_failure(error, "Could not create a permit"));
                }
            }
        }
        if ui
            .button("Permit always with these arguments")
            .on_hover_text("Save a shell rule matching this command's canonical arguments.")
            .clicked()
        {
            match self.stage.exact_permit_rule() {
                Ok(rule) => {
                    self.decision = Some(Some(AgentChatPipelinePermission::SaveRule(rule)));
                    self.rule_error = None;
                }
                Err(error) => {
                    self.rule_error =
                        Some(capture_gui_failure(error, "Could not create a permit rule"));
                }
            }
        }
        if ui.button("Permit always with any arguments").clicked() {
            match ShellRuleExpression::for_operation_decision(
                &self.stage.operation_name,
                None,
                AgentApprovalRule::Allow,
            ) {
                Ok(rule) => {
                    self.decision = Some(Some(AgentChatPipelinePermission::SaveRule(rule)));
                    self.rule_error = None;
                }
                Err(error) => {
                    self.rule_error =
                        Some(capture_gui_failure(error, "Could not create a permit rule"));
                }
            }
        }
        if ui.button("Refine permissions in new chat").clicked() {
            *refinement = Some(AgentChatRuleRefinement {
                command: self.stage.command.clone(),
                invocation: self.stage.invocation.clone(),
            });
        }
    }
}

fn permission_preview(permission: &AgentChatPipelinePermission) -> String {
    match permission {
        AgentChatPipelinePermission::SaveRule(rule) => {
            format!("Will save permit rule · {}", rule.as_str())
        }
        AgentChatPipelinePermission::RecordPermit(permit) => {
            let note = permit
                .note
                .as_deref()
                .unwrap_or("Scoped permit ready to record");
            format!("Will record · {note}")
        }
    }
}
