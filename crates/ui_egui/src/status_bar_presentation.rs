use eframe::egui::Button;
use eframe::egui::Ui;
use eframe::egui::containers::menu::SubMenuButton;
use eframe::egui::vec2;
use facet::Facet;

/// How background work and log notices are presented in the desktop window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub(crate) enum StatusBarPresentation {
    /// Reserve a bottom status bar so activity does not cover page content.
    #[default]
    Docked,
    /// Show active work and log notices as floating bottom-right toasts.
    Floating,
    /// Hide the status bar and floating activity toasts.
    Hidden,
}

impl StatusBarPresentation {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Docked => "Docked status bar",
            Self::Floating => "Floating toasts",
            Self::Hidden => "Hidden",
        }
    }

    pub(crate) fn picker(&mut self, ui: &mut Ui, label: &str) {
        ui.label(label);
        let button = Button::new(self.label())
            .right_text(SubMenuButton::RIGHT_ARROW)
            .min_size(vec2(138.0, ui.spacing().interact_size.y));
        SubMenuButton::from_button(button).ui(ui, |ui| {
            for value in [Self::Docked, Self::Floating, Self::Hidden] {
                if ui.selectable_value(self, value, value.label()).clicked() {
                    ui.close();
                }
            }
        });
        ui.end_row();
    }
}
