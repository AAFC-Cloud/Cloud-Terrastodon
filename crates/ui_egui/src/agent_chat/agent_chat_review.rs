use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use tokio::sync::oneshot::Sender;

/// One decision tied to a particular tool or command in an active turn.
pub(super) struct AgentChatReview {
    pub title: &'static str,
    pub summary: String,
    pub answer: Sender<bool>,
}

impl AgentChatReview {
    pub(super) fn show(&self, ui: &mut Ui) -> Option<bool> {
        ui.strong(self.title);
        ScrollArea::vertical()
            .id_salt(self.title)
            .max_height(140.0)
            .show(ui, |ui| ui.monospace(&self.summary));
        ui.horizontal(|ui| {
            if ui.button("Approve once").clicked() {
                Some(true)
            } else if ui.button("Deny").clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    }
}
