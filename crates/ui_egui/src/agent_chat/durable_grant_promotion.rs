use super::durable_chat::background;
use crate::review_response_draft_editor::ReviewResponseDraftEditor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::ReviewSubmission;
use cloud_terrastodon_shell::agent_chat::ChatSnapshot;
use cloud_terrastodon_shell::agent_chat::ChatToolCall;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Ui;
use eyre::Result;
use jiff::Timestamp;

/// A future grant is opt-in. The original stage and its answer stay unchanged.
#[derive(Default)]
pub(super) enum DurableGrantPromotion {
    #[default]
    Inactive,
    Editing {
        request: Box<OperationAuthorizationDecisionRequest>,
        editor: Box<ReviewResponseDraftEditor>,
    },
    Recorded,
}

impl DurableGrantPromotion {
    pub(super) fn requires_confirmation(stage: &AgentShellStage) -> Result<bool> {
        Ok(stage.rule_change.is_some()
            || stage
                .built_in()?
                .is_some_and(AgentShellCommand::requires_interactive_approval))
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        index: usize,
    ) -> Result<bool> {
        let stage = &call.stages[index];
        if stage.arguments.is_none()
            || stage.review.evaluation.requires_confirmation
            || Self::requires_confirmation(&stage.review.stage)?
        {
            ui.weak("Confirmation is required for each run.");
            return Ok(true);
        }
        let mut selected = matches!(self, Self::Editing { .. });
        if ui
            .add(ShellCheckbox::new(&mut selected, "Permit future calls"))
            .changed()
        {
            *self = if selected {
                let request = stage
                    .restored()
                    .stage
                    .to_decision_request(ExecutionOrigin::Agent, chat.review_scope(call.id));
                let editor = ReviewResponseDraftEditor::for_promotion(&request)?;
                Self::Editing {
                    request: Box::new(request),
                    editor: Box::new(editor),
                }
            } else {
                Self::Inactive
            };
        }
        Ok(match self {
            Self::Editing { request, editor } => editor.show_promotion(ui, request),
            _ => true,
        })
    }

    pub(super) fn append(&self, submission: &mut ReviewSubmission, index: usize) -> Result<()> {
        if let Self::Editing { request, editor } = self {
            submission.grant(
                index,
                request,
                editor
                    .permit
                    .into_permit_details(request, Timestamp::now())?,
                vec![],
            )?;
        }
        Ok(())
    }

    pub(super) fn show_completed(
        &mut self,
        ui: &mut Ui,
        rules: &AgentApprovalStore,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        index: usize,
    ) -> Result<()> {
        let saved = ui.make_persistent_id(("promotion", call.id, index));
        if ui
            .data_mut(|data| data.remove_temp::<bool>(saved))
            .is_some()
        {
            *self = Self::Recorded;
        }
        if matches!(self, Self::Recorded) {
            ui.weak("Permit recorded");
            return Ok(());
        }
        let valid = self.show(ui, chat, call, index)?;
        if matches!(self, Self::Editing { .. }) && ReviewResponseDraftEditor::submit(ui, valid) {
            let mut submission =
                ReviewSubmission::notebook().in_profile(chat.status.profile.clone());
            self.append(&mut submission, index)?;
            let rules = rules.clone();
            background(ui, chat.status.chat_id, move |ctx| {
                submission.submit(
                    &OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?,
                    Some(&rules),
                )?;
                ctx.data_mut(|data| data.insert_temp(saved, true));
                Ok(())
            });
        }
        Ok(())
    }
}
