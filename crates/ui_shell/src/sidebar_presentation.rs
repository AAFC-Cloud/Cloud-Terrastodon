use crate::sidebar_state::SidebarState;
use eframe::egui::Button;
use eframe::egui::Ui;
use eframe::egui::containers::menu::SubMenuButton;
use eframe::egui::vec2;
use facet::Facet;

/// How a sidebar starts when a new pane is created. Once visible, users
/// can resize it or hide it vertically without changing the split default.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum SidebarPresentation {
    Shown,
    #[default]
    Folded,
    Collapsed,
}

impl SidebarPresentation {
    #[must_use]
    pub fn initial_state(self) -> SidebarState {
        match self {
            Self::Shown => SidebarState::expanded(),
            Self::Folded => SidebarState::icons_only(),
            Self::Collapsed => SidebarState::expanded().collapsed_vertically(),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Shown => "Shown",
            Self::Folded => "Folded",
            Self::Collapsed => "Collapsed",
        }
    }

    pub fn picker(&mut self, ui: &mut Ui, label: &str) {
        ui.label(label);
        // A ComboBox would replace the open context menu in egui's popup
        // memory. A submenu keeps the parent alive while choosing a mode.
        let button = Button::new(self.label())
            .right_text(SubMenuButton::RIGHT_ARROW)
            .min_size(vec2(105.0, ui.spacing().interact_size.y));
        SubMenuButton::from_button(button).ui(ui, |ui| {
            for value in [Self::Shown, Self::Folded, Self::Collapsed] {
                if ui.selectable_value(self, value, value.label()).clicked() {
                    ui.close();
                }
            }
        });
        ui.end_row();
    }
}
