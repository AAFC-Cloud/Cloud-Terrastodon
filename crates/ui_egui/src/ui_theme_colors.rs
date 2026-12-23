use eframe::egui::Color32;
use eframe::egui::Visuals;

/// Theme-aware chrome palette replacing hardcoded light-only fills so Light and
/// Dark modes remain cohesive across toolbars, rails, panels, tabs, and rows.
pub(crate) struct UiThemeColors;

impl UiThemeColors {
    #[must_use]
    pub(crate) fn central_panel_fill(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            visuals.panel_fill
        } else {
            Color32::WHITE
        }
    }

    #[must_use]
    pub(crate) fn chrome_bar_fill(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_rgb(30, 34, 40)
        } else {
            Color32::from_rgb(245, 248, 251)
        }
    }

    #[must_use]
    pub(crate) fn sidebar_fill(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_rgb(24, 27, 32)
        } else {
            Color32::from_rgb(250, 250, 250)
        }
    }

    #[must_use]
    pub(crate) fn nav_item_fill(visuals: &Visuals, active: bool) -> Color32 {
        if visuals.dark_mode {
            if active {
                Color32::from_rgb(36, 62, 88)
            } else {
                Color32::from_rgb(42, 46, 54)
            }
        } else if active {
            Color32::from_rgb(229, 241, 251)
        } else {
            Color32::from_rgb(237, 235, 233)
        }
    }

    #[must_use]
    pub(crate) fn split_divider_fill(visuals: &Visuals, highlighted: bool) -> Color32 {
        if highlighted {
            Color32::from_rgb(0, 120, 212)
        } else if visuals.dark_mode {
            Color32::from_gray(58)
        } else {
            Color32::from_gray(224)
        }
    }

    #[must_use]
    pub(crate) fn subtle_card_fill(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_rgb(34, 38, 45)
        } else {
            Color32::from_rgb(248, 250, 252)
        }
    }
}
