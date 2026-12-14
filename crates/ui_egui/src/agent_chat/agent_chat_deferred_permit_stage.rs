use super::agent_chat_deferred_stage_grant_draft::AgentChatDeferredStageGrantDraft;
use super::agent_chat_permit_draft::AgentChatPermitDraft;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use crate::capture_gui_failure::capture_gui_failure;
use crate::reflected_value_editor::ReflectedValueEditor;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentShellStage;
use eframe::egui::Button;
use eframe::egui::Ui;
use eyre::Result;
use jiff::Timestamp;
use teamy_tracing::DiagnosticReport;

/// One stage approved once whose permit-more-than-once decision was deferred until results arrive.
pub(super) struct AgentChatDeferredPermitStage {
    pub stage: AgentShellStage,
    grant: AgentChatDeferredStageGrantDraft,
    rule_error: Option<DiagnosticReport>,
}

impl AgentChatDeferredPermitStage {
    pub(super) fn new(
        stage: AgentShellStage,
        _scope_context: &OperationAuthorizationScopeContext,
    ) -> Self {
        Self {
            stage,
            grant: AgentChatDeferredStageGrantDraft::default(),
            rule_error: None,
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Option<AgentChatRuleRefinement> {
        let mut refinement = None;
        ui.horizontal_wrapped(|ui| {
            AgentChatTerminalStyle::show_command(ui, &self.stage.invocation);
            if ui
                .add(Button::new("Refine permissions in new chat").frame_when_inactive(false))
                .clicked()
            {
                refinement = Some(AgentChatRuleRefinement {
                    command: self.stage.command.clone(),
                    invocation: self.stage.invocation.clone(),
                });
            }
        });

        let has_canonical_arguments = self.stage.canonical_arguments.is_some();
        self.grant.normalize_for_context(
            offer_scoped_permits,
            scope_context,
            has_canonical_arguments,
        );
        let mut editor = AgentChatPermitDraft::configure_editor(
            ReflectedValueEditor::new(),
            scope_context,
            self.stage.canonical_arguments.as_ref(),
        )
        .with_enum_options::<AgentChatDeferredStageGrantDraft>(
            Some(Box::new(move |index, _| {
                offer_scoped_permits
                    || index != AgentChatDeferredStageGrantDraft::VARIANT_SCOPED_PERMIT
            })),
            None,
            None,
        );
        if editor.show_grid(
            ui,
            ("deferred-stage-grant", &self.stage.operation_name),
            "Grant",
            &mut self.grant,
        ) {
            self.grant.normalize_for_context(
                offer_scoped_permits,
                scope_context,
                has_canonical_arguments,
            );
            self.rule_error = None;
        }

        if let Some(error) = &self.rule_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("{:#}", error.report));
        }
        refinement
    }

    pub(super) fn build_promotion(
        &mut self,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<Option<(String, AgentChatPipelinePermission)>> {
        self.grant.normalize_for_context(
            offer_scoped_permits,
            scope_context,
            self.stage.canonical_arguments.is_some(),
        );
        match self.grant.build_permission(&self.stage, scope_context, now) {
            Ok(permission) => {
                self.rule_error = None;
                Ok(permission.map(|permission| (self.stage.invocation.clone(), permission)))
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.rule_error = Some(capture_gui_failure(
                    error,
                    "Could not create a future permission",
                ));
                Err(eyre::eyre!(message))
            }
        }
    }
}
