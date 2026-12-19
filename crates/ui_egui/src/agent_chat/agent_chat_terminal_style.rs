use crate::terminal_text_style::TerminalTextStyle;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::Ui;
use teamy_tracing::gui::escape_display;

/// Presentation of a command line in the chat transcript or permission review.
pub(super) struct AgentChatTerminalStyle;

impl AgentChatTerminalStyle {
    const COMMAND_PADDING: i8 = 8;

    pub(super) fn show_command(ui: &mut Ui, command: &str) {
        Self::show_command_line(ui, &format!("$ {command}"));
    }

    pub(super) fn show_command_line(ui: &mut Ui, command: &str) {
        Frame::new()
            .fill(TerminalTextStyle::BACKGROUND)
            .corner_radius(5)
            .inner_margin(Self::COMMAND_PADDING)
            .show(ui, |ui| {
                let command = RichText::new(escape_display(command))
                    .monospace()
                    .color(TerminalTextStyle::FOREGROUND);
                ui.add(Label::new(command).selectable(true).wrap());
            });
    }
}
