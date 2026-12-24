use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::Ui;

/// Per-tab editing draft and validation error for the default Omnibar address field.
#[derive(Clone, Debug, Default)]
pub struct ShellOmnibarState {
    pub draft: Option<String>,
    pub error: Option<String>,
    pub focus_requested: bool,
}

impl ShellOmnibarState {
    #[must_use]
    pub fn editing(&self) -> bool {
        self.draft.is_some()
    }

    pub fn handle_shortcuts(&mut self, ui: &Ui) {
        if ui.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::L)) {
            self.focus_requested = true;
            if self.draft.is_none() {
                self.draft = Some(String::new());
            }
        }
    }

    pub fn cancel(&mut self) {
        self.draft = None;
        self.error = None;
        self.focus_requested = false;
    }
}
