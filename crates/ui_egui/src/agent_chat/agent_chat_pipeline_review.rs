use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction;
use super::agent_chat_pipeline_stage::AgentChatPipelineStage;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Layout;
use eframe::egui::Ui;
use std::fmt::Write;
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
}

impl AgentChatPipelineReview {
    pub(super) fn new(
        stages: Vec<AgentShellStageEvaluation>,
        actions: Option<UnboundedSender<AgentChatPipelineReviewAction>>,
        scope_context: OperationAuthorizationScopeContext,
        offer_scoped_permits: bool,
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

    pub(super) fn show(&mut self, ui: &mut Ui, command: &str) -> Option<AgentChatRuleRefinement> {
        ui.horizontal(|ui| {
            ui.strong("Tool command");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(Button::new("Copy command").frame_when_inactive(false))
                    .clicked()
                {
                    ui.ctx().copy_text(command.to_owned());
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
        let mut refinement = None;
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
                        index != 0,
                        pending && !self.denied,
                        self.offer_scoped_permits,
                        &self.scope_context,
                        status,
                    )
                })
                .inner;
            refinement = refinement.or(request);
            if stage.denied_by_user() {
                self.denied = true;
            }
        }
        if self.denied {
            ui.weak("Pipeline denied");
        }
        self.finish_if_decided();
        refinement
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
        let decision = if self
            .stages
            .iter()
            .any(|stage| matches!(stage.decision(), Some(AgentChatReviewDecision::DenyAndStop)))
        {
            AgentChatReviewDecision::DenyAndStop
        } else if self.denied {
            AgentChatReviewDecision::DenyAndContinue
        } else {
            if self.stages.iter().any(AgentChatPipelineStage::needs_decision) {
                return;
            }
            AgentChatReviewDecision::Approve(
                self.stages
                    .iter()
                    .enumerate()
                    .filter_map(|(index, stage)| match stage.decision() {
                        Some(AgentChatReviewDecision::Approve(Some(permission))) => {
                            Some((index, permission.clone()))
                        }
                        _ => None,
                    })
                    .collect(),
            )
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
        let refinement = click(&mut review, "Refine permissions in new chat").unwrap();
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
        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(rules)) =
            decision.try_recv()?
        else {
            panic!("expected authorization for both pending stages");
        };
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
        let mut review = AgentChatPipelineReview::new(evaluated, Some(actions), scope_context, true);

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
            .find(|(_, node)| node.label() == Some("Grant permit (This thread, 8 hours)"))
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

        let AgentChatPipelineReviewAction::Decide(AgentChatReviewDecision::Approve(permissions)) =
            decision.try_recv()?
        else {
            panic!("expected recorded permit approval");
        };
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
}
