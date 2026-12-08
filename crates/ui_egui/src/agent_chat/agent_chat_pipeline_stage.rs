use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_command_rule_description::describe_rule;
use crate::capture_gui_failure::capture_gui_failure;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentCommandRule;
use cloud_terrastodon_shell::AgentCommandRuleEvaluation;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eframe::egui::Align;
use eframe::egui::CollapsingHeader;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::Result;
use std::collections::BTreeMap;
use std::fmt::Write;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::escape_display;

/// A stage's parsed command, rule evaluation, and inline approval interaction.
pub(super) struct AgentChatPipelineStage {
    stage: AgentShellStage,
    evaluation: AgentCommandRuleEvaluation,
    decision: Option<AgentChatReviewDecision<Option<AgentChatPipelinePermission>>>,
    rule_error: Option<DiagnosticReport>,
}

impl AgentChatPipelineStage {
    pub(super) fn new(
        AgentShellStageEvaluation { stage, evaluation }: AgentShellStageEvaluation,
    ) -> Self {
        Self {
            stage,
            evaluation,
            decision: None,
            rule_error: None,
        }
    }

    pub(super) fn invocation(&self) -> &str {
        &self.stage.invocation
    }

    pub(super) fn update_evaluation(&mut self, evaluation: AgentCommandRuleEvaluation) {
        self.evaluation = evaluation;
    }

    pub(super) fn decision(
        &self,
    ) -> Option<&AgentChatReviewDecision<Option<AgentChatPipelinePermission>>> {
        self.decision.as_ref()
    }

    pub(super) fn read_scope(&self) -> Option<&ResolvedAuthenticationScope> {
        self.stage.read_scope().ok().flatten()
    }

    pub(super) fn mark_read_permitted(&mut self, scopes: &[ResolvedAuthenticationScope]) {
        if self.needs_decision()
            && self
                .read_scope()
                .is_some_and(|scope| scopes.contains(scope))
        {
            self.evaluation.effective_rule = AgentApprovalRule::Allow;
        }
    }

    pub(super) fn needs_decision(&self) -> bool {
        self.stage.will_execute
            && self.evaluation.effective_rule == AgentApprovalRule::Ask
            && self.decision.is_none()
    }

    pub(super) fn denied_by_rule(&self) -> bool {
        self.stage.will_execute && self.evaluation.effective_rule == AgentApprovalRule::Deny
    }

    pub(super) fn denied_by_user(&self) -> bool {
        matches!(
            self.decision,
            Some(AgentChatReviewDecision::DenyAndContinue | AgentChatReviewDecision::DenyAndStop)
        )
    }

    pub(super) fn status(
        &self,
        saved: bool,
        read_granted: bool,
        cancelled: bool,
        pipeline_denied: bool,
    ) -> &'static str {
        if !self.stage.will_execute {
            return "Skipped · type inspection";
        }
        match self.decision {
            Some(_) if self.denied_by_rule() => "Denied by rule",
            Some(AgentChatReviewDecision::Approve(None)) => "Permitted once",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::GrantReadScope,
            ))) if read_granted => "Read grant added for this thread",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::GrantReadScope,
            ))) if cancelled || pipeline_denied => "Read grant discarded",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::GrantReadScope,
            ))) => "Read grant requested",
            Some(AgentChatReviewDecision::Approve(Some(_))) if saved => "Permit rule saved",
            Some(AgentChatReviewDecision::Approve(Some(_))) if cancelled => "Permit rule cancelled",
            Some(AgentChatReviewDecision::Approve(Some(_))) if pipeline_denied => {
                "Permit rule discarded"
            }
            Some(AgentChatReviewDecision::Approve(Some(_))) => "Permit rule requested",
            Some(AgentChatReviewDecision::DenyAndContinue) => "Denied · continued",
            Some(AgentChatReviewDecision::DenyAndStop) => "Denied · reply stopped",
            None => match self.evaluation.effective_rule {
                AgentApprovalRule::Allow
                    if self.evaluation.configured_rule == AgentApprovalRule::Ask =>
                {
                    "Permitted by thread read grant"
                }
                AgentApprovalRule::Allow => "Permitted always",
                AgentApprovalRule::Deny => "Denied by rule",
                AgentApprovalRule::Ask if cancelled => "Cancelled",
                AgentApprovalRule::Ask if pipeline_denied => "Blocked",
                AgentApprovalRule::Ask if self.stage.rule_change.is_some() => {
                    "Rule change · approval required"
                }
                AgentApprovalRule::Ask if self.requires_interactive_approval() => {
                    "Confirmation required for each run"
                }
                AgentApprovalRule::Ask
                    if self.evaluation.configured_rule == AgentApprovalRule::Allow =>
                {
                    "Ask · forced review"
                }
                AgentApprovalRule::Ask => "Ask always",
            },
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        piped: bool,
        pending: bool,
        offer_read_scope: bool,
        status: &str,
    ) -> Option<AgentChatRuleRefinement> {
        let can_decide = pending && self.needs_decision();
        let prefix = if piped { "| " } else { "  " };
        let command = format!("{prefix}{}", self.invocation());
        let row_height =
            AgentChatTerminalStyle::command_line_height(ui).max(ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), row_height),
            Layout::right_to_left(Align::Center),
            |ui| {
                self.show_status(ui, status, can_decide);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    AgentChatTerminalStyle::show_command_line(ui, &command);
                });
            },
        );
        if let Some(rule) = &self.stage.rule_change {
            ui.label(escape_display(&format!(
                "Propose rule for {} · {}",
                rule.command(),
                describe_rule(rule)
            )));
        }
        let refinement = can_decide
            .then(|| {
                ui.horizontal_wrapped(|ui| self.show_decision_buttons(ui, offer_read_scope))
                    .inner
            })
            .flatten();
        if let Some(error) = &self.rule_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("{:#}", error.report));
        }
        if let Some(identity) = &self.stage.resolved_scope {
            ui.weak(escape_display(&identity.to_string()));
        }
        for note in &self.stage.notes {
            ui.weak(note);
        }
        if let Some(AgentChatReviewDecision::Approve(Some(
            AgentChatPipelinePermission::SaveRule(rule),
        ))) = &self.decision
        {
            ui.weak(escape_display(&describe_rule(rule)));
        }
        if !self.evaluation.matched_rules.is_empty() || !self.evaluation.near_matches.is_empty() {
            CollapsingHeader::new(format!(
                "{} matching · {} near-matching rules",
                self.evaluation.matched_rules.len(),
                self.evaluation.near_matches.len(),
            ))
            .show(ui, |ui| {
                for (label, rule) in self.rules() {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(label);
                        ui.label(escape_display(&describe_rule(rule)));
                    });
                }
            });
        }
        refinement
    }

    pub(super) fn write_rules(&self, transcript: &mut String) {
        if let Some(identity) = &self.stage.resolved_scope {
            let _ = writeln!(transcript, "  {identity}");
        }
        for (label, rule) in self.rules() {
            let _ = writeln!(transcript, "  {label} · {}", describe_rule(rule));
        }
        if let Some(AgentChatReviewDecision::Approve(Some(
            AgentChatPipelinePermission::SaveRule(rule),
        ))) = &self.decision
        {
            let _ = writeln!(transcript, "  Chosen rule · {}", describe_rule(rule));
        }
    }

    fn rules(&self) -> impl Iterator<Item = (&'static str, &AgentCommandRule)> {
        self.evaluation
            .matched_rules
            .iter()
            .map(|rule| ("Matched", rule))
            .chain(
                self.evaluation
                    .near_matches
                    .iter()
                    .map(|rule| ("Near match", rule)),
            )
    }

    fn show_status(&self, ui: &mut Ui, status: &str, pending: bool) {
        let color = if self.denied_by_rule() || self.denied_by_user() {
            ui.visuals().error_fg_color
        } else if pending {
            ui.visuals().warn_fg_color
        } else {
            ui.visuals().weak_text_color()
        };
        ui.label(RichText::new(status).color(color));
    }

    fn show_decision_buttons(
        &mut self,
        ui: &mut Ui,
        offer_read_scope: bool,
    ) -> Option<AgentChatRuleRefinement> {
        if ui.button("Permit once").clicked() {
            self.decision = Some(AgentChatReviewDecision::Approve(None));
        }
        let mut refinement = None;
        if self.stage.rule_change.is_none() && !self.requires_interactive_approval() {
            if offer_read_scope
                && let Some(scope) = self.read_scope()
                && ui
                    .button("Permit reads for this scope in this thread")
                    .on_hover_text(escape_display(&scope.to_string()))
                    .clicked()
            {
                self.decision = Some(AgentChatReviewDecision::Approve(Some(
                    AgentChatPipelinePermission::GrantReadScope,
                )));
            }
            if ui
                .button("Permit always with these arguments")
                .on_hover_text(
                    "Match this command's parsed arguments, including positional arguments.",
                )
                .clicked()
            {
                self.permit_always(self.stage.exact_permit_rule());
            }
            if ui.button("Permit always with any arguments").clicked() {
                self.permit_always(AgentCommandRule::new(
                    &self.stage.command,
                    BTreeMap::new(),
                    AgentApprovalRule::Allow,
                ));
            }
            if ui.button("Refine permissions in new chat").clicked() {
                refinement = Some(AgentChatRuleRefinement {
                    command: self.stage.command.clone(),
                    invocation: self.stage.invocation.clone(),
                });
            }
        }
        if ui.button("Deny and continue").clicked() {
            self.decision = Some(AgentChatReviewDecision::DenyAndContinue);
        }
        if ui.button("Deny and stop").clicked() {
            self.decision = Some(AgentChatReviewDecision::DenyAndStop);
        }
        refinement
    }

    fn requires_interactive_approval(&self) -> bool {
        AgentShellCommand::resolve(&self.stage.command)
            .is_ok_and(AgentShellCommand::requires_interactive_approval)
    }

    fn permit_always(&mut self, rule: Result<AgentCommandRule>) {
        match rule {
            Ok(rule) => {
                self.decision = Some(AgentChatReviewDecision::Approve(Some(
                    AgentChatPipelinePermission::SaveRule(rule),
                )));
                self.rule_error = None;
            }
            Err(error) => {
                self.rule_error =
                    Some(capture_gui_failure(error, "Could not create a permit rule"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eyre::Result;

    #[test]
    fn a_short_approved_command_uses_one_row_in_a_tall_transcript() -> Result<()> {
        let evaluation = "echo hello"
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?
            .remove(0);
        let mut stage = AgentChatPipelineStage::new(evaluation);
        let output = Context::default().run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                let status = stage.status(false, false, false, false);
                let top = ui.cursor().min.y;
                stage.show(ui, false, false, false, status);
                let consumed_height = ui.cursor().min.y - top;
                assert!(
                    (0.0..64.0).contains(&consumed_height),
                    "approval row height {consumed_height}"
                );
            },
        );
        output.drop_without_applying_deltas();
        Ok(())
    }
}
