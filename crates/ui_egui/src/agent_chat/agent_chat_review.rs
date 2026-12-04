use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use crate::portal_tab_open::PortalTabOpen;
use eframe::egui::Button;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use teamy_cancellation::CancellationScope;
use tokio::sync::oneshot::Sender;

/// One decision tied to a particular tool or command in an active turn.
pub(super) struct AgentChatReview {
    pub title: &'static str,
    pub summary: String,
    pub notes: Vec<&'static str>,
    pub tool_result_index: Option<usize>,
    pub answer: Sender<AgentChatReviewDecision>,
}

impl AgentChatReview {
    pub(super) fn show(
        &self,
        ui: &mut Ui,
        result: Option<&AgentChatToolResult>,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
    ) -> Option<AgentChatReviewDecision> {
        ui.strong(self.title);
        let disclosure = self.tool_result_index.is_some();
        let result = result.filter(|result| Some(result.index) == self.tool_result_index);
        let can_approve = !disclosure
            || result
                .is_some_and(|result| result.status == AgentChatToolResultStatus::AwaitingApproval);
        if disclosure {
            ui.label(&self.summary);
            if result.is_none() {
                ui.weak("The result is unavailable for review.");
            }
        } else {
            ScrollArea::vertical()
                .id_salt(self.title)
                .max_height(140.0)
                .show(ui, |ui| {
                    AgentChatTerminalStyle::show_command(ui, &self.summary);
                    for note in &self.notes {
                        ui.label(*note);
                    }
                });
        }
        let decision = ui
            .horizontal_wrapped(|ui| {
                let approve = if disclosure {
                    "Share once"
                } else {
                    "Approve once"
                };
                if ui.add_enabled(can_approve, Button::new(approve)).clicked() {
                    Some(AgentChatReviewDecision::Approve(()))
                } else if ui.button("Deny and continue").clicked() {
                    Some(AgentChatReviewDecision::DenyAndContinue)
                } else if ui.button("Deny and stop").clicked() {
                    Some(AgentChatReviewDecision::DenyAndStop)
                } else {
                    None
                }
            })
            .inner;
        if decision.is_none()
            && let Some(result) = result
        {
            result.show_preview(ui, scope, false, navigation);
        }
        decision
    }
}
use super::agent_chat_review_decision::AgentChatReviewDecision;
