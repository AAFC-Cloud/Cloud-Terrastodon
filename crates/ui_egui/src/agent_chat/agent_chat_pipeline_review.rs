use super::agent_chat_command_view_mode::AgentChatCommandViewMode;
use super::agent_chat_deny_follow_up::AgentChatDenyFollowUp;
use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_approval::AgentChatPipelineApproval;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_response_draft::AgentChatPipelineResponseDraft;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction;
use super::agent_chat_pipeline_stage::AgentChatPipelineStage;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_transcript::bubble_header_actions_width;
use super::agent_chat_transcript::show_bubble_header_with_actions;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::format_token_count::format_token_count;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_value_editor::ReflectedValueEditor;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Grid;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use jiff::Timestamp;
use std::fmt::Write;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;
use tokio::sync::mpsc::UnboundedSender;

/// A parsed pipeline and its approval record, kept together in the transcript.
pub(super) struct AgentChatPipelineReview {
    stages: Vec<AgentChatPipelineStage>,
    scope_context: OperationAuthorizationScopeContext,
    actions: Option<UnboundedSender<AgentChatPipelineReviewAction>>,
    refreshing: bool,
    cancelled: bool,
    denied: bool,
    saved: bool,
    offer_scoped_permits: bool,
    permits_recorded: bool,
    tool_result_rule: AgentApprovalRule,
    response: AgentChatPipelineResponseDraft,
    view_mode: AgentChatCommandViewMode,
}

impl AgentChatPipelineReview {
    pub(super) fn new(
        stages: Vec<AgentShellStageEvaluation>,
        actions: Option<UnboundedSender<AgentChatPipelineReviewAction>>,
        scope_context: OperationAuthorizationScopeContext,
        offer_scoped_permits: bool,
        tool_result_rule: AgentApprovalRule,
    ) -> Self {
        let stages: Vec<_> = stages
            .into_iter()
            .map(|stage| AgentChatPipelineStage::new(stage, &scope_context))
            .collect();
        Self {
            denied: stages.iter().any(AgentChatPipelineStage::denied_by_rule),
            stages,
            scope_context,
            actions,
            refreshing: false,
            cancelled: false,
            saved: false,
            offer_scoped_permits,
            permits_recorded: false,
            tool_result_rule,
            response: AgentChatPipelineResponseDraft::default_for_tool_result_rule(
                tool_result_rule,
            ),
            view_mode: AgentChatCommandViewMode::default(),
        }
    }

    pub(super) fn is_pending(&self) -> bool {
        self.actions.is_some()
    }

    #[cfg(test)]
    pub(super) fn take_actions(
        &mut self,
    ) -> Option<UnboundedSender<AgentChatPipelineReviewAction>> {
        self.actions.take()
    }

    pub(super) fn cancel(&mut self) {
        self.cancelled |= self.actions.take().is_some();
        self.refreshing = false;
        for stage in &mut self.stages {
            stage.clear_deferred_after_results();
        }
    }

    pub(super) fn retry(&mut self) {
        if let Some(actions) = &self.actions
            && !self.refreshing
        {
            if actions.send(AgentChatPipelineReviewAction::Retry).is_ok() {
                self.refreshing = true;
            } else {
                self.cancel();
            }
        }
    }

    pub(super) fn apply_refreshed_rules(&mut self, stages: Vec<AgentShellStageEvaluation>) {
        if !self.refreshing {
            return;
        }
        // The worker reevaluates the same prepared pipeline in its original order.
        debug_assert_eq!(self.stages.len(), stages.len());
        for (stage, refreshed) in self.stages.iter_mut().zip(stages) {
            stage.update_evaluation(refreshed.evaluation);
        }
        self.denied |= self
            .stages
            .iter()
            .any(AgentChatPipelineStage::denied_by_rule);
        self.refreshing = false;
        self.finish_if_automatically_resolved();
    }

    pub(super) fn mark_rules_saved(&mut self) {
        self.saved = true;
    }

    pub(super) fn mark_permits_recorded(&mut self) {
        self.permits_recorded = true;
    }

    pub(super) fn mark_deferred_review_completed(&mut self) {
        for stage in &mut self.stages {
            stage.clear_deferred_after_results();
        }
    }

    pub(super) fn apply_stage_promotion(
        &mut self,
        stage_index: usize,
        permission: AgentChatPipelinePermission,
    ) {
        match &permission {
            AgentChatPipelinePermission::SaveRule(_) => self.saved = true,
            AgentChatPipelinePermission::RecordPermit(_) => self.permits_recorded = true,
        }
        if let Some(stage) = self.stages.get_mut(stage_index) {
            stage.apply_post_run_promotion(permission);
        }
    }

    pub(super) fn apply_stage_promotion_by_invocation(
        &mut self,
        invocation: &str,
        permission: AgentChatPipelinePermission,
    ) {
        match &permission {
            AgentChatPipelinePermission::SaveRule(_) => self.saved = true,
            AgentChatPipelinePermission::RecordPermit(_) => self.permits_recorded = true,
        }
        if let Some(stage) = self
            .stages
            .iter_mut()
            .find(|stage| stage.invocation() == invocation)
        {
            stage.apply_post_run_promotion(permission);
        }
    }

    pub(super) fn record_stage_error(&mut self, stage_index: usize, error: DiagnosticReport) {
        if let Some(stage) = self.stages.get_mut(stage_index) {
            stage.record_rule_error(error);
        }
    }

    #[cfg(test)]
    pub(super) fn show(&mut self, ui: &mut Ui, command: &str) -> Option<AgentChatTranscriptAction> {
        let mut navigation = None;
        teamy_cancellation::CancellationToken::new()
            .with_scope(|scope| {
                eyre::Ok(self.show_with_heading_color(
                    ui,
                    command,
                    None,
                    ui.visuals().strong_text_color(),
                    None,
                    None,
                    &scope,
                    &mut navigation,
                ))
            })
            .unwrap()
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Pipeline review renders the command card with optional paired error/result copy context."
    )]
    pub(super) fn show_with_heading_color(
        &mut self,
        ui: &mut Ui,
        command: &str,
        token_rate: Option<AgentChatTokenRate>,
        heading_color: Color32,
        paired_error: Option<&str>,
        paired_result: Option<&AgentChatToolResult>,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
    ) -> Option<AgentChatTranscriptAction> {
        let has_structured_view = self
            .stages
            .iter()
            .any(AgentChatPipelineStage::has_args_snapshot);
        if !has_structured_view {
            self.view_mode = AgentChatCommandViewMode::Cli;
        }
        let mut action_labels = vec!["Copy command"];
        if paired_error.is_some() {
            action_labels.push("Copy with error");
        } else if paired_result.is_some() {
            action_labels.push("Copy with output");
        }
        if self.refreshing {
            action_labels.push("Checking rules…");
        } else if self.is_pending() {
            action_labels.push("Retry");
        }
        let actions_width = bubble_header_actions_width(ui, &action_labels);
        show_bubble_header_with_actions(
            ui,
            actions_width,
            true,
            |ui| {
                ui.label(RichText::new("Tool command").strong().color(heading_color));
                let mut metric = format!(
                    "≈{} text tokens",
                    format_token_count(estimate_text_tokens(command))
                );
                if let Some(rate) = token_rate {
                    metric.push_str(" · ");
                    metric.push_str(&rate.format_rate());
                }
                let tooltip = match token_rate {
                    Some(rate) => format!(
                        "Estimate for the tool command string requested by the model.\n{}",
                        rate.format_detail("Ollama generated", None)
                    ),
                    None => {
                        "Estimate for the tool command string requested by the model.".to_owned()
                    }
                };
                ui.add(Label::new(RichText::new(metric).weak()).truncate())
                    .on_hover_text(tooltip);
            },
            |ui| {
                if ui
                    .add(Button::new("Copy command").frame_when_inactive(false))
                    .clicked()
                {
                    ui.ctx().copy_text(command.to_owned());
                }
                if let Some(error) = paired_error {
                    if ui
                        .add(Button::new("Copy with error").frame_when_inactive(false))
                        .clicked()
                    {
                        ui.ctx()
                            .copy_text(format!("{command}\n\n{}", plain_message_text(error)));
                    }
                } else if let Some(result) = paired_result
                    && ui
                        .add(Button::new("Copy with output").frame_when_inactive(false))
                        .clicked()
                {
                    ui.ctx()
                        .copy_text(format!("{command}\n\n{}", result.render_for_copy(scope)));
                }
                if self.refreshing {
                    ui.weak("Checking rules…");
                } else if self.is_pending()
                    && ui
                        .button("Retry")
                        .on_hover_text("Re-evaluate the pipeline using the current saved rules")
                        .clicked()
                {
                    self.retry();
                }
            },
        );
        if has_structured_view {
            ui.horizontal_wrapped(|ui| {
                for mode in AgentChatCommandViewMode::ALL {
                    ui.selectable_value(&mut self.view_mode, mode, mode.label());
                }
            });
        }
        let pending = self.is_pending() && !self.refreshing;
        let mut action = None;
        let can_promote_after_run = !self.is_pending() && !self.cancelled && !self.denied;
        let asking_indices: Vec<_> = self
            .stages
            .iter()
            .enumerate()
            .filter_map(|(i, stage)| {
                (pending && !self.denied && stage.needs_decision()).then_some(i)
            })
            .collect();
        let mut submit = false;
        for index in 0..self.stages.len() {
            let stage = &mut self.stages[index];
            let status = stage.status(
                self.saved,
                self.permits_recorded,
                self.cancelled,
                self.denied,
            );
            let request = ui
                .push_id(index, |ui| {
                    stage.show(
                        ui,
                        index,
                        pending && !self.denied,
                        can_promote_after_run,
                        self.offer_scoped_permits,
                        &self.scope_context,
                        status,
                        self.view_mode,
                        scope,
                        navigation,
                    )
                })
                .inner;
            action = action.or(request);
            if asking_indices.len() > 1
                && asking_indices.contains(&index)
                && self.response.is_permit()
            {
                let stage_index = index;
                let offer_scoped_permits = self.offer_scoped_permits;
                let scope_context = &self.scope_context;
                ui.indent(("multi-stage-grant-indent", stage_index), |ui| {
                    Grid::new(("multi-stage-grant-grid", stage_index))
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            stage.show_grant_draft_rows(
                                ui,
                                stage_index,
                                offer_scoped_permits,
                                scope_context,
                            );
                        });
                });

                if stage.allows_grant_customization()
                    && ui
                        .add(
                            Button::new("Refine permissions in new chat")
                                .frame_when_inactive(false),
                        )
                        .clicked()
                {
                    action = action.or_else(|| {
                        Some(AgentChatTranscriptAction::Refine(
                            stage.refinement_request(),
                        ))
                    });
                }
            }
            // A shell-wide Ask can require approval even when each stage is allowed.
            if asking_indices.last() == Some(&index)
                || (asking_indices.is_empty()
                    && pending
                    && !self.denied
                    && index + 1 == self.stages.len())
            {
                ui.add_space(4.0);
                let (submitted, refinement) =
                    self.show_response_builder(ui, command, &asking_indices);
                action = action.or(refinement.map(AgentChatTranscriptAction::Refine));
                submit = submitted;
            }
        }
        if submit {
            self.submit(&asking_indices);
        }
        if self.denied {
            ui.weak("Pipeline denied");
        } else if !self.is_pending()
            && !self.cancelled
            && self.tool_result_rule != AgentApprovalRule::Deny
            && let AgentChatPipelineResponseDraft::Permit { after_running } = self.response
            && after_running
                != AgentChatOutputSharingChoice::default_for_rule(self.tool_result_rule)
        {
            ui.weak(format!("After running · {}", after_running.label()));
        }
        action
    }

    pub(super) fn write_transcript(&self, transcript: &mut String) {
        for (index, stage) in self.stages.iter().enumerate() {
            let prefix = if index == 0 { "" } else { "| " };
            let _ = writeln!(
                transcript,
                "{prefix}{} [{}]",
                stage.invocation(),
                stage.status(
                    self.saved,
                    self.permits_recorded,
                    self.cancelled,
                    self.denied
                ),
            );
            stage.write_rules(transcript);
        }
    }

    fn show_response_builder(
        &mut self,
        ui: &mut Ui,
        command: &str,
        asking_indices: &[usize],
    ) -> (bool, Option<AgentChatRuleRefinement>) {
        let mut refinement = None;
        let was_permit = self.response.is_permit();
        let single_stage = (asking_indices.len() == 1).then(|| asking_indices[0]);

        Grid::new(("pipeline-response-grid", command))
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                let mut decision_editor =
                    ReflectedValueEditor::new().with_enum::<AgentChatPipelineResponseDraft>();
                let decision_changed =
                    decision_editor.show_enum_selector_row(ui, "Decision", &mut self.response);
                if decision_changed && !was_permit && self.response.is_permit() {
                    self.response = AgentChatPipelineResponseDraft::default_for_tool_result_rule(
                        self.tool_result_rule,
                    );
                }
                match &mut self.response {
                    AgentChatPipelineResponseDraft::Permit { after_running } => {
                        if let Some(stage_index) = single_stage {
                            let offer_scoped_permits = self.offer_scoped_permits;
                            let scope_context = &self.scope_context;
                            self.stages[stage_index].show_grant_draft_rows(
                                ui,
                                stage_index,
                                offer_scoped_permits,
                                scope_context,
                            );
                        }
                        show_after_running_row(ui, self.tool_result_rule, after_running);
                    }
                    AgentChatPipelineResponseDraft::Deny(deny) => {
                        ReflectedValueEditor::new()
                            .with_enum::<AgentChatDenyFollowUp>()
                            .show_grid_rows(ui, "Deny", deny);
                    }
                }
            });

        ui.add_space(4.0);
        let mut submitted = false;
        ui.horizontal_wrapped(|ui| {
            submitted = ui
                .add(
                    Button::new(RichText::new("Submit").strong().color(Color32::WHITE))
                        .fill(Color32::from_rgb(0, 103, 184))
                        .stroke(Stroke::NONE)
                        .corner_radius(6)
                        .min_size(Vec2::new(72.0, 26.0)),
                )
                .clicked();
            if let Some(stage_index) = single_stage
                && self.stages[stage_index].allows_grant_customization()
                && ui
                    .add(Button::new("Refine permissions in new chat").frame_when_inactive(false))
                    .clicked()
            {
                refinement = Some(self.stages[stage_index].refinement_request());
            }
        });
        (submitted, refinement)
    }

    fn submit(&mut self, asking_indices: &[usize]) {
        if !self.is_pending() || self.refreshing {
            return;
        }
        let decision = match &self.response {
            AgentChatPipelineResponseDraft::Deny(deny) => {
                for &stage_index in asking_indices {
                    self.stages[stage_index].commit_denial(deny.clone().into_decision());
                }
                self.denied = true;
                deny.clone().into_decision()
            }
            AgentChatPipelineResponseDraft::Permit { after_running } => {
                let now = Timestamp::now();
                let mut resolved = Vec::with_capacity(asking_indices.len());
                let mut failed = false;
                for &stage_index in asking_indices {
                    match self.stages[stage_index].preview_submit_permit(
                        self.offer_scoped_permits,
                        &self.scope_context,
                        now,
                    ) {
                        Ok(outcome) => resolved.push((stage_index, outcome)),
                        Err(_) => failed = true,
                    }
                }
                if failed {
                    return;
                }
                let mut permissions = Vec::new();
                let mut deferred_stages = Vec::new();
                for (stage_index, (permission, deferred)) in resolved {
                    if let Some(permission) = &permission {
                        permissions.push((stage_index, permission.clone()));
                    }
                    if deferred {
                        deferred_stages.push(stage_index);
                    }
                    self.stages[stage_index].commit_permit(permission, deferred);
                }
                AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                    permissions,
                    deferred_stages,
                    output_sharing: (self.tool_result_rule != AgentApprovalRule::Deny)
                        .then_some(*after_running),
                })
            }
        };
        if let Some(actions) = self.actions.take() {
            self.cancelled = actions
                .send(AgentChatPipelineReviewAction::Decide(decision))
                .is_err();
        }
    }

    fn finish_if_automatically_resolved(&mut self) {
        if !self.is_pending() || self.refreshing {
            return;
        }
        let decision = if self.denied {
            AgentChatReviewDecision::deny_and_continue(None)
        } else if !self
            .stages
            .iter()
            .any(AgentChatPipelineStage::needs_decision)
        {
            let output_sharing = match self.response {
                AgentChatPipelineResponseDraft::Permit { after_running }
                    if self.tool_result_rule != AgentApprovalRule::Deny =>
                {
                    Some(after_running)
                }
                _ => None,
            };
            AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                permissions: Vec::new(),
                deferred_stages: Vec::new(),
                output_sharing,
            })
        } else {
            return;
        };
        if let Some(actions) = self.actions.take() {
            self.cancelled = actions
                .send(AgentChatPipelineReviewAction::Decide(decision))
                .is_err();
        }
    }
}

fn show_after_running_row(
    ui: &mut Ui,
    tool_result_rule: AgentApprovalRule,
    after_running: &mut AgentChatOutputSharingChoice,
) {
    let mut editor = if tool_result_rule == AgentApprovalRule::Deny {
        ReflectedValueEditor::new().with_custom::<AgentChatOutputSharingChoice>(|ui, _| {
            ui.weak("Output withheld by policy");
            false
        })
    } else {
        ReflectedValueEditor::new().with_enum_labels::<AgentChatOutputSharingChoice>(
            |index, variant| {
                AgentChatOutputSharingChoice::from_variant_index(index).map_or_else(
                    || variant.effective_name().to_owned(),
                    |choice| choice.label().to_owned(),
                )
            },
        )
    };
    editor.show_grid_rows(ui, "After running", after_running);
}

#[cfg(test)]
mod tests {
    use super::super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
    use super::*;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::Role;
    use eframe::egui::accesskit::TreeId;
    use tokio::sync::mpsc;

    fn run_frame(
        context: &Context,
        review: &mut AgentChatPipelineReview,
        command: &str,
        events: Vec<Event>,
    ) -> (eframe::egui::FullOutput, Option<AgentChatTranscriptAction>) {
        let mut action = None;
        let mut frame = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 640.0))),
                events,
                ..Default::default()
            },
            |ui| action = review.show(ui, command),
        );
        frame.textures_delta.clear();
        (frame, action)
    }

    fn click_nth(
        context: &Context,
        review: &mut AgentChatPipelineReview,
        command: &str,
        label: &str,
        occurrence: usize,
    ) -> Option<AgentChatTranscriptAction> {
        let (frame, _) = run_frame(context, review, command, Vec::new());
        let tree = frame.platform_output.accesskit_update.unwrap();
        let mut matches: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
            .collect();
        matches.sort_by(|(_, a), (_, b)| {
            let a_y = a.bounds().map_or(f64::INFINITY, |bounds| bounds.y0);
            let b_y = b.bounds().map_or(f64::INFINITY, |bounds| bounds.y0);
            a_y.total_cmp(&b_y)
        });
        let (target, _) = matches.get(occurrence).unwrap_or_else(|| {
            panic!("approval control {label:?} occurrence {occurrence} is missing")
        });
        run_frame(
            context,
            review,
            command,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *target,
                data: None,
            })],
        )
        .1
    }

    fn click(
        context: &Context,
        review: &mut AgentChatPipelineReview,
        command: &str,
        label: &str,
    ) -> Option<AgentChatTranscriptAction> {
        click_nth(context, review, command, label, 0)
    }

    #[test]
    fn inline_approval_can_start_refinement_and_save_an_exact_rule() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let azure = "az resource-group list --account personal --tenant personal";
        let command = format!("account list | {azure} | select name");
        let evaluated_stages = || {
            command
                .parse::<CloudTerrastodonShellExpression>()?
                .approval_evaluations(&policy)
        };
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-1")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated_stages()?,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        // Both stage 0 ("account list") and stage 1 (azure) ask; refine stage 1.
        let Some(AgentChatTranscriptAction::Refine(refinement)) = click_nth(
            &context,
            &mut review,
            &command,
            "Refine permissions in new chat",
            1,
        ) else {
            panic!("expected rule refinement action for stage 1");
        };
        assert_eq!(refinement.command, "azure resource-group list");
        assert_eq!(refinement.invocation, azure);
        assert_eq!(
            decision.try_recv().err(),
            Some(mpsc::error::TryRecvError::Empty)
        );

        click(&context, &mut review, &command, "Retry");
        assert!(matches!(
            decision.try_recv()?,
            AgentChatPipelineReviewAction::Retry
        ));
        review.apply_refreshed_rules(evaluated_stages()?);

        // Leave stage 0 on "Once", switch stage 1's Grant to "Permanent rule" (defaults to Equivalent arguments), then Submit.
        click_nth(&context, &mut review, &command, "Once", 1);
        click(&context, &mut review, &command, "Permanent rule");
        click(&context, &mut review, &command, "Submit");

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected authorization for both pending stages");
        };
        assert_eq!(
            approval.output_sharing,
            Some(AgentChatOutputSharingChoice::ShareAutomatically)
        );
        let rules = approval.permissions;
        assert_eq!(rules.len(), 1);
        let (index, AgentChatPipelinePermission::SaveRule(rule)) = &rules[0] else {
            panic!("expected a saved shell rule");
        };
        assert_eq!(*index, 1);
        assert!(rule.as_str().contains("AzureResourceGroupListArgs"));
        assert!(rule.as_str().contains("personal"));
        assert!(rule.as_str().contains("permit --equivalent-args"));
        Ok(())
    }

    #[test]
    fn grant_editor_for_a_pipeline_can_vary_one_argument() -> eyre::Result<()> {
        let command = "az resource-group list --account personal --tenant personal | select name";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?;
        let first = &evaluated[0].stage;
        let expected = cloud_terrastodon_shell::ShellRuleExpression::for_varying_arguments(
            &first.operation_name,
            first.canonical_arguments.as_ref().unwrap(),
            &["account".into()],
        )?;
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            OperationAuthorizationScopeContext::default().with_thread_id("grant-test"),
            true,
            AgentApprovalRule::Allow,
        );
        let context = Context::default();
        context.enable_accesskit();
        click(&context, &mut review, command, "Once");
        click(&context, &mut review, command, "Permanent rule");
        click(&context, &mut review, command, "Equivalent arguments");
        click(&context, &mut review, command, "Vary selected arguments");
        let (frame, _) = run_frame(&context, &mut review, command, vec![]);
        let y = |label: &str| {
            frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    eframe::egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.pos.y)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"))
        };
        assert!(y("Submit") < y("| select name"));
        click(&context, &mut review, command, "account");
        click(&context, &mut review, command, "Submit");
        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected approval")
        };
        let (0, AgentChatPipelinePermission::SaveRule(rule)) = &approval.permissions[0] else {
            panic!("expected a rule for the first stage")
        };
        assert!(rule.as_str().contains("--except-arguments"));
        assert_eq!(rule.as_str(), expected.as_str());
        Ok(())
    }

    #[test]
    fn permanent_rule_arguments_dropdown_selects_any_arguments_without_contradiction()
    -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-any-args")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        // Switch Grant -> Permanent rule, then Arguments -> Any arguments, then Submit.
        click(&context, &mut review, command, "Once");
        click(&context, &mut review, command, "Permanent rule");

        // Verify scope/budget/duration controls are NOT rendered for Permanent rule.
        let (frame, _) = run_frame(&context, &mut review, command, Vec::new());
        let tree = frame.platform_output.accesskit_update.unwrap();
        assert!(
            !tree.nodes.iter().any(|(_, node)| {
                node.label() == Some("This notebook") || node.value() == Some("This notebook")
            }),
            "Permanent rule must not expose Scoped permit controls"
        );

        click(&context, &mut review, command, "Equivalent arguments");
        click(&context, &mut review, command, "Any arguments");
        click(&context, &mut review, command, "Submit");

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected permanent rule approval");
        };
        assert_eq!(approval.permissions.len(), 1);
        let (0, AgentChatPipelinePermission::SaveRule(rule)) = &approval.permissions[0] else {
            panic!("expected SaveRule permission");
        };
        assert!(rule.as_str().contains("AzureResourceGroupListArgs"));
        assert!(!rule.as_str().contains("--equivalent-args"));
        Ok(())
    }

    #[test]
    fn inline_approval_can_grant_a_thread_scoped_eight_hour_permit() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        // Exercise the same durable stage projection used by a reopened chat.
        use cloud_terrastodon_shell::agent_chat::ChatReviewStage;
        let stages: Vec<_> = evaluated.into_iter().map(ChatReviewStage::from).collect();
        let saved: Vec<ChatReviewStage> = facet_json::from_str(&facet_json::to_string(&stages)?)?;
        let evaluated = saved.iter().map(ChatReviewStage::restored).collect();
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-42")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        click(&context, &mut review, command, "Once");
        click(&context, &mut review, command, "Scoped permit");
        click(&context, &mut review, command, "Submit");

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected recorded permit approval");
        };
        assert_eq!(
            approval.output_sharing,
            Some(AgentChatOutputSharingChoice::ShareAutomatically)
        );
        let permissions = approval.permissions;
        assert_eq!(permissions.len(), 1);
        let (0, AgentChatPipelinePermission::RecordPermit(permit)) = &permissions[0] else {
            panic!("expected RecordPermit permission");
        };
        assert_eq!(
            permit.scope,
            OperationAuthorizationScope::Thread("thread-42".to_owned())
        );
        assert!(permit.grant_timespan.is_some());
        Ok(())
    }

    #[test]
    fn inline_approval_can_switch_output_sharing_before_approving() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-output")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        click(&context, &mut review, command, "Share output");
        click(&context, &mut review, command, "Review output first");
        click(&context, &mut review, command, "Submit");

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected pipeline approval");
        };
        assert_eq!(
            approval.output_sharing,
            Some(AgentChatOutputSharingChoice::ReviewBeforeSharing)
        );
        Ok(())
    }

    #[test]
    fn inline_approval_can_defer_permit_decision_until_after_results() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-defer")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        click(&context, &mut review, command, "Once");
        click(&context, &mut review, command, "Once, decide after results");
        click(&context, &mut review, command, "Submit");

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected pipeline approval");
        };
        assert_eq!(approval.deferred_stages, vec![0]);
        assert!(approval.permissions.is_empty());
        Ok(())
    }

    #[test]
    fn inline_denial_hides_permit_controls_and_includes_optional_reason_text() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-deny-reason")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        // While Permit is selected, Deny reason input must not exist.
        let (initial, _) = run_frame(&context, &mut review, command, Vec::new());
        let initial_tree = initial.platform_output.accesskit_update.unwrap();
        assert!(
            !initial_tree
                .nodes
                .iter()
                .any(|(_, node)| node.role() == Role::TextInput),
            "Deny reason field must not be rendered while Permit is selected"
        );

        // Switch Decision from Permit -> Deny.
        click(&context, &mut review, command, "Permit");
        click(&context, &mut review, command, "Deny");

        // Verify Permit-only controls (Grant, After running) are hidden and Deny fields appear.
        let (after_deny, _) = run_frame(&context, &mut review, command, Vec::new());
        let tree = after_deny.platform_output.accesskit_update.unwrap();
        assert!(
            !tree.nodes.iter().any(|(_, node)| {
                node.label() == Some("Share output")
                    || node.value() == Some("Share output")
                    || node.label() == Some("Once")
                    || node.value() == Some("Once")
            }),
            "Permit-only controls must be hidden while Deny is selected"
        );
        let (input_target, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextInput)
            .expect("deny reason text field should be visible under Deny");

        run_frame(
            &context,
            &mut review,
            command,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: *input_target,
                data: None,
            })],
        );
        run_frame(
            &context,
            &mut review,
            command,
            vec![Event::Text("limit to 5 rows first".to_owned())],
        );
        click(&context, &mut review, command, "Submit");

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::DenyAndContinue {
            reason,
        }) = decision.try_recv()?
        else {
            panic!("expected DenyAndContinue decision with reason");
        };
        assert_eq!(reason.as_deref(), Some("limit to 5 rows first"));
        let mut transcript = String::new();
        review.write_transcript(&mut transcript);
        assert!(transcript.contains("Deny reason · limit to 5 rows first"));
        Ok(())
    }

    #[test]
    fn inline_denial_can_select_stop_reply_and_submit() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-deny-stop")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Allow,
        );

        let context = Context::default();
        context.enable_accesskit();

        click(&context, &mut review, command, "Permit");
        click(&context, &mut review, command, "Deny");
        click(&context, &mut review, command, "Continue turn");
        click(&context, &mut review, command, "Stop reply");
        click(&context, &mut review, command, "Submit");

        assert!(matches!(
            decision.try_recv()?,
            AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::DenyAndStop {
                reason: None
            })
        ));
        Ok(())
    }

    #[test]
    fn policy_denied_tool_result_keeps_after_running_read_only_and_submits_none() -> eyre::Result<()>
    {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-withheld")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (actions, mut decision) = mpsc::unbounded_channel();
        let mut review = AgentChatPipelineReview::new(
            evaluated,
            Some(actions),
            scope_context,
            true,
            AgentApprovalRule::Deny,
        );

        let context = Context::default();
        context.enable_accesskit();

        let (frame, _) = run_frame(&context, &mut review, command, Vec::new());
        let tree = frame.platform_output.accesskit_update.unwrap();
        assert!(
            !tree.nodes.iter().any(|(_, node)| {
                node.value() == Some("Share output") || node.value() == Some("Review output first")
            }),
            "output sharing dropdown must not be editable when tool results are denied by policy"
        );

        click(&context, &mut review, command, "Submit");
        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(approval)) =
            decision.try_recv()?
        else {
            panic!("expected pipeline approval");
        };
        assert_eq!(approval.output_sharing, None);
        Ok(())
    }
}
