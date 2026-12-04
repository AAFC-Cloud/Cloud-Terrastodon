use super::agent_chat_pipeline_stage::AgentChatPipelineStage;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use cloud_terrastodon_shell::AgentCommandRule;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Layout;
use eframe::egui::Ui;
use std::fmt::Write;
use tokio::sync::oneshot::Sender;

/// A parsed pipeline and its approval record, kept together in the transcript.
pub(super) struct AgentChatPipelineReview {
    stages: Vec<AgentChatPipelineStage>,
    answer: Option<Sender<AgentChatReviewDecision<Vec<AgentCommandRule>>>>,
    cancelled: bool,
    denied: bool,
    saved: bool,
}

impl AgentChatPipelineReview {
    pub(super) fn new(
        stages: Vec<AgentShellStageEvaluation>,
        answer: Option<Sender<AgentChatReviewDecision<Vec<AgentCommandRule>>>>,
    ) -> Self {
        let stages: Vec<_> = stages
            .into_iter()
            .map(AgentChatPipelineStage::new)
            .collect();
        Self {
            denied: stages.iter().any(AgentChatPipelineStage::denied_by_rule),
            stages,
            answer,
            cancelled: false,
            saved: false,
        }
    }

    pub(super) fn is_pending(&self) -> bool {
        self.answer.is_some()
    }

    #[cfg(test)]
    pub(super) fn take_answer(
        &mut self,
    ) -> Option<Sender<AgentChatReviewDecision<Vec<AgentCommandRule>>>> {
        self.answer.take()
    }

    pub(super) fn cancel(&mut self) {
        self.cancelled |= self.answer.take().is_some();
    }

    pub(super) fn mark_rules_saved(&mut self) {
        self.saved = true;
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
            });
        });
        let pending = self.is_pending();
        let mut refinement = None;
        for (index, stage) in self.stages.iter_mut().enumerate() {
            let status = stage.status(self.saved, self.cancelled, self.denied);
            let request = ui
                .push_id(index, |ui| {
                    stage.show(ui, index != 0, pending && !self.denied, status)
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
                stage.status(self.saved, self.cancelled, self.denied),
            );
            stage.write_rules(transcript);
        }
    }

    fn finish_if_decided(&mut self) {
        if self.answer.is_none() {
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
        } else if self
            .stages
            .iter()
            .any(AgentChatPipelineStage::needs_decision)
        {
            return;
        } else {
            AgentChatReviewDecision::Approve(
                self.stages
                    .iter()
                    .filter_map(|stage| match stage.decision() {
                        Some(AgentChatReviewDecision::Approve(Some(rule))) => Some(rule.clone()),
                        _ => None,
                    })
                    .collect(),
            )
        };
        if let Some(answer) = self.answer.take() {
            self.cancelled = answer.send(decision).is_err();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::AgentShellCommand;
    use cloud_terrastodon_shell::AgentShellStage;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Vec2;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;
    use std::collections::BTreeMap;
    use tokio::sync::oneshot;

    #[test]
    fn inline_approval_can_start_refinement_and_save_an_exact_rule() -> eyre::Result<()> {
        let policy = AgentApprovalPolicy::default();
        let evaluated_stage = |name: &str, invocation: &str, arguments| {
            let command = AgentShellCommand::resolve(name)?;
            let evaluation = policy.evaluate_command(command, &arguments);
            eyre::Ok(AgentShellStageEvaluation {
                stage: AgentShellStage {
                    command: command.name.clone(),
                    invocation: invocation.to_owned(),
                    arguments,
                    will_execute: true,
                    resolved_identity: None,
                    notes: Vec::new(),
                    rule_change: None,
                },
                evaluation,
            })
        };
        let arguments = BTreeMap::from([
            (String::from("account"), String::from("personal")),
            (String::from("tenant"), String::from("personal")),
        ]);
        let azure = "az resource-group list --account personal --tenant personal";
        let command = format!("account list | {azure} | select alias");
        let (answer, mut decision) = oneshot::channel();
        let mut review = AgentChatPipelineReview::new(
            vec![
                evaluated_stage("account list", "account list", BTreeMap::new())?,
                evaluated_stage("az resource-group list", azure, arguments)?,
                evaluated_stage("select", "select alias", BTreeMap::new())?,
            ],
            Some(answer),
        );

        let context = Context::default();
        context.enable_accesskit();
        let mut draw = |events| {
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
        let mut click = |label| {
            let (frame, _) = draw(Vec::new());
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
            draw(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *target,
                data: None,
            })])
            .1
        };
        click("Permit once");
        let refinement = click("Refine permissions in new chat").unwrap();
        assert_eq!(refinement.command, "azure resource-group list");
        assert_eq!(refinement.invocation, azure);
        assert_eq!(
            decision.try_recv().err(),
            Some(oneshot::error::TryRecvError::Empty)
        );
        click("Permit always with these arguments");
        let AgentChatReviewDecision::Approve(rules) = decision.try_recv()? else {
            panic!("expected authorization for both pending stages");
        };
        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].exact_arguments().unwrap(),
            ["--account", "personal", "--tenant", "personal"],
        );
        Ok(())
    }
}
