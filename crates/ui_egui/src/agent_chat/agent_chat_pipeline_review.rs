use super::agent_chat_command_view_mode::AgentChatCommandViewMode;
use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_approval::AgentChatPipelineApproval;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction;
use super::agent_chat_pipeline_stage::AgentChatPipelineStage;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::format_token_count::format_token_count;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::Ui;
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
    output_sharing: AgentChatOutputSharingChoice,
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
            output_sharing: AgentChatOutputSharingChoice::default_for_rule(tool_result_rule),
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
        self.finish_if_decided();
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
        ui.horizontal_wrapped(|ui| {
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
                None => "Estimate for the tool command string requested by the model.".to_owned(),
            };
            ui.weak(metric).on_hover_text(tooltip);
            if has_structured_view {
                for mode in AgentChatCommandViewMode::ALL {
                    ui.selectable_value(&mut self.view_mode, mode, mode.label());
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
            });
        });
        let pending = self.is_pending() && !self.refreshing;
        if pending && !self.denied {
            ui.horizontal_wrapped(|ui| {
                ui.weak("After running:");
                if self.tool_result_rule == AgentApprovalRule::Deny {
                    ui.weak("Output withheld by policy");
                } else {
                    ui.selectable_value(
                        &mut self.output_sharing,
                        AgentChatOutputSharingChoice::ShareAutomatically,
                        AgentChatOutputSharingChoice::ShareAutomatically.label(),
                    )
                    .on_hover_text(
                        "Share the command output with the model automatically (within the byte budget).",
                    );
                    ui.selectable_value(
                        &mut self.output_sharing,
                        AgentChatOutputSharingChoice::ReviewBeforeSharing,
                        AgentChatOutputSharingChoice::ReviewBeforeSharing.label(),
                    )
                    .on_hover_text(
                        "Run the command, then pause so you can inspect the output before sharing it with the model.",
                    );
                }
            });
        }
        let mut action = None;
        let can_promote_after_run = !self.is_pending() && !self.cancelled && !self.denied;
        for (index, stage) in self.stages.iter_mut().enumerate() {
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
            if stage.denied_by_user() {
                self.denied = true;
            }
        }
        if self.denied {
            ui.weak("Pipeline denied");
        } else if !self.is_pending()
            && !self.cancelled
            && self.tool_result_rule != AgentApprovalRule::Deny
            && self.output_sharing != AgentChatOutputSharingChoice::default_for_rule(self.tool_result_rule)
        {
            ui.weak(format!("After running · {}", self.output_sharing.label()));
        }
        self.finish_if_decided();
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

    fn finish_if_decided(&mut self) {
        if !self.is_pending() || self.refreshing {
            return;
        }
        let decision = if let Some(stop_stage) = self.stages.iter().find(|stage| {
            matches!(
                stage.decision(),
                Some(AgentChatReviewDecision::DenyAndStop { .. })
            )
        }) {
            AgentChatReviewDecision::deny_and_stop(
                stop_stage
                    .decision()
                    .and_then(AgentChatReviewDecision::deny_reason)
                    .map(str::to_owned),
            )
        } else if self.denied {
            let reason = self
                .stages
                .iter()
                .find_map(|stage| stage.decision().and_then(AgentChatReviewDecision::deny_reason))
                .map(str::to_owned);
            AgentChatReviewDecision::deny_and_continue(reason)
        } else {
            if self.stages.iter().any(AgentChatPipelineStage::needs_decision) {
                return;
            }
            AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                permissions: self
                    .stages
                    .iter()
                    .enumerate()
                    .filter_map(|(index, stage)| match stage.decision() {
                        Some(AgentChatReviewDecision::Approve(Some(permission))) => {
                            Some((index, permission.clone()))
                        }
                        _ => None,
                    })
                    .collect(),
                deferred_stages: self
                    .stages
                    .iter()
                    .enumerate()
                    .filter_map(|(index, stage)| stage.deferred_after_results().then_some(index))
                    .collect(),
                output_sharing: (self.tool_result_rule != AgentApprovalRule::Deny)
                    .then_some(self.output_sharing),
            })
        };
        if let Some(actions) = self.actions.take() {
            self.cancelled = actions
                .send(AgentChatPipelineReviewAction::Decide(decision))
                .is_err();
        }
    }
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
    use eframe::egui::Vec2;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::Role;
    use eframe::egui::accesskit::TreeId;
    use tokio::sync::mpsc;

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
        let draw = |review: &mut AgentChatPipelineReview, events| {
            let mut refinement = None;
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| refinement = review.show(ui, &command),
            );
            frame.textures_delta.clear();
            (frame, refinement)
        };
        let click = |review: &mut AgentChatPipelineReview, label| {
            let (frame, _) = draw(review, Vec::new());
            let tree = frame.platform_output.accesskit_update.unwrap();
            let (target, _) = tree
                .nodes
                .iter()
                .filter(|(_, node)| node.label() == Some(label))
                .min_by(|(_, a), (_, b)| {
                    let a = a.bounds().map_or(f64::INFINITY, |bounds| bounds.y0);
                    let b = b.bounds().map_or(f64::INFINITY, |bounds| bounds.y0);
                    a.total_cmp(&b)
                })
                .unwrap_or_else(|| panic!("approval control {label:?} is missing"));
            draw(
                review,
                vec![Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Click,
                    target_tree: TreeId::ROOT,
                    target_node: *target,
                    data: None,
                })],
            )
            .1
        };
        click(&mut review, "Permit once");
        let Some(AgentChatTranscriptAction::Refine(refinement)) =
            click(&mut review, "Refine permissions in new chat")
        else {
            panic!("expected rule refinement action");
        };
        assert_eq!(refinement.command, "azure resource-group list");
        assert_eq!(refinement.invocation, azure);
        assert_eq!(
            decision.try_recv().err(),
            Some(mpsc::error::TryRecvError::Empty)
        );
        click(&mut review, "Retry");
        assert!(matches!(
            decision.try_recv()?,
            AgentChatPipelineReviewAction::Retry
        ));
        review.apply_refreshed_rules(evaluated_stages()?);
        click(&mut review, "Permit always with these arguments");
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
    fn inline_approval_can_grant_a_thread_scoped_eight_hour_permit() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let command = "az resource-group list --account personal --tenant personal";
        let evaluated = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&policy)?;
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
        let mut frame = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        frame.textures_delta.clear();
        let tree = frame.platform_output.accesskit_update.take().unwrap();
        let (target, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Grant permit (This notebook, 8 hours)"))
            .expect("Grant permit button should be visible");
        let mut clicked = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                events: vec![Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Click,
                    target_tree: TreeId::ROOT,
                    target_node: *target,
                    data: None,
                })],
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        clicked.textures_delta.clear();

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
        let click = |review: &mut AgentChatPipelineReview, label| {
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                    ..Default::default()
                },
                |ui| {
                    review.show(ui, command);
                },
            );
            frame.textures_delta.clear();
            let tree = frame.platform_output.accesskit_update.take().unwrap();
            let (target, _) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap_or_else(|| panic!("control {label:?} should be visible"));
            let mut clicked = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                    events: vec![Event::AccessKitActionRequest(ActionRequest {
                        action: Action::Click,
                        target_tree: TreeId::ROOT,
                        target_node: *target,
                        data: None,
                    })],
                    ..Default::default()
                },
                |ui| {
                    review.show(ui, command);
                },
            );
            clicked.textures_delta.clear();
        };

        click(&mut review, "Review output first");
        click(&mut review, "Permit once");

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
        let mut frame = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        frame.textures_delta.clear();
        let tree = frame.platform_output.accesskit_update.take().unwrap();
        let (target, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Permit once, decide after results"))
            .expect("defer permit button should be visible");
        let mut clicked = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                events: vec![Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Click,
                    target_tree: TreeId::ROOT,
                    target_node: *target,
                    data: None,
                })],
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        clicked.textures_delta.clear();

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
    fn inline_denial_includes_optional_reason_text() -> eyre::Result<()> {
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
        let mut frame = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        frame.textures_delta.clear();
        let tree = frame.platform_output.accesskit_update.take().unwrap();
        let (input_target, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextInput)
            .expect("deny reason text field should be visible");
        let (deny_target, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Deny and continue"))
            .expect("Deny and continue button should be visible");

        let mut focused = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                events: vec![Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Focus,
                    target_tree: TreeId::ROOT,
                    target_node: *input_target,
                    data: None,
                })],
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        focused.textures_delta.clear();

        let mut typed = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                events: vec![Event::Text("limit to 5 rows first".to_owned())],
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        typed.textures_delta.clear();

        let mut clicked = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                events: vec![Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Click,
                    target_tree: TreeId::ROOT,
                    target_node: *deny_target,
                    data: None,
                })],
                ..Default::default()
            },
            |ui| {
                review.show(ui, command);
            },
        );
        clicked.textures_delta.clear();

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
}
