use crate::terminal_text_style::TerminalTextStyle;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use teamy_tracing::gui::escape_display;

/// Presentation of a command line in the chat transcript or permission review.
pub(super) struct AgentChatTerminalStyle;

impl AgentChatTerminalStyle {
    const COMMAND_PADDING: i8 = 8;

    pub(super) fn show_command(ui: &mut Ui, command: &str) {
        Self::show_command_line(ui, &format!("$ {command}"));
    }

    pub(super) fn command_line_height(ui: &Ui) -> f32 {
        ui.text_style_height(&TextStyle::Monospace) + 2.0 * f32::from(Self::COMMAND_PADDING)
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
