use eframe::egui::Color32;
use eframe::egui::Visuals;

/// Theme-aware chrome palette replacing hardcoded light-only fills so Light and
/// Dark modes remain cohesive across toolbars, rails, panels, tabs, chips,
/// inputs, and tables.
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

    /// Background fill for resource/about/scope navigation tiles.
    #[must_use]
    pub(crate) fn navigation_tile_fill(
        visuals: &Visuals,
        selected: bool,
        hovered: bool,
    ) -> Option<Color32> {
        if visuals.dark_mode {
            match (selected, hovered) {
                (false, false) => None,
                (false, true) => Some(Color32::from_rgb(42, 47, 55)),
                (true, false) => Some(Color32::from_rgb(33, 55, 79)),
                (true, true) => Some(Color32::from_rgb(42, 68, 96)),
            }
        } else {
            match (selected, hovered) {
                (false, false) => None,
                (false, true) => Some(Color32::from_gray(240)),
                (true, false) => Some(Color32::from_gray(228)),
                (true, true) => Some(Color32::from_gray(218)),
            }
        }
    }

    /// Row hover and selection background for inventory and reflected tables.
    #[must_use]
    pub(crate) fn table_row_fill(
        visuals: &Visuals,
        selected: bool,
        hovered: bool,
    ) -> Option<Color32> {
        if visuals.dark_mode {
            match (selected, hovered) {
                (false, false) => None,
                (false, true) => Some(Color32::from_rgb(38, 43, 50)),
                (true, false) => Some(Color32::from_rgb(32, 54, 78)),
                (true, true) => Some(Color32::from_rgb(42, 68, 96)),
            }
        } else {
            match (selected, hovered) {
                (false, false) => None,
                (false, true) => Some(Color32::from_gray(244)),
                (true, false) => Some(Color32::from_gray(229)),
                (true, true) => Some(Color32::from_gray(213)),
            }
        }
    }

    #[must_use]
    pub(crate) fn table_divider_color(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_gray(56)
        } else {
            Color32::from_gray(202)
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
            Color32::from_rgb(246, 249, 252)
        }
    }

    #[must_use]
    pub(crate) fn subtle_border_color(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_gray(64)
        } else {
            Color32::from_rgb(214, 214, 214)
        }
    }

    #[must_use]
    pub(crate) fn subtle_hover_fill(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_rgb(38, 46, 56)
        } else {
            Color32::from_rgb(243, 248, 252)
        }
    }

    #[must_use]
    pub(crate) fn input_bg_fill(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            visuals.extreme_bg_color
        } else {
            Color32::WHITE
        }
    }

    #[must_use]
    pub(crate) fn primary_ink(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            visuals.text_color()
        } else {
            Color32::from_rgb(41, 40, 39)
        }
    }

    #[must_use]
    pub(crate) fn input_border_color(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_gray(96)
        } else {
            Color32::from_rgb(138, 136, 134)
        }
    }

    /// `(inactive, hovered, active)` fills for filter chips and query pills.
    #[must_use]
    pub(crate) fn chip_fills(visuals: &Visuals) -> (Color32, Color32, Color32) {
        if visuals.dark_mode {
            (
                Color32::from_rgb(34, 52, 70),
                Color32::from_rgb(42, 66, 90),
                Color32::from_rgb(50, 78, 106),
            )
        } else {
            (
                Color32::from_rgb(225, 239, 248),
                Color32::from_rgb(205, 228, 245),
                Color32::from_rgb(190, 219, 239),
            )
        }
    }

    /// `(key, value)` fills for Azure tag key/value pill segments.
    #[must_use]
    pub(crate) fn tag_segment_fills(visuals: &Visuals) -> (Color32, Color32) {
        if visuals.dark_mode {
            (Color32::from_rgb(34, 52, 70), Color32::from_rgb(42, 48, 56))
        } else {
            (
                Color32::from_rgb(225, 239, 248),
                Color32::from_rgb(242, 246, 249),
            )
        }
    }

    #[must_use]
    pub(crate) fn link_text_color(visuals: &Visuals) -> Color32 {
        if visuals.dark_mode {
            Color32::from_rgb(100, 181, 246)
        } else {
            Color32::from_rgb(0, 95, 184)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(color: Color32) -> u16 {
        (u16::from(color.r()) + u16::from(color.g()) + u16::from(color.b())) / 3
    }

    #[test]
    fn dark_mode_surfaces_stay_dark_and_readable() {
        let dark = Visuals::dark();
        let light = Visuals::light();

        for color in [
            UiThemeColors::central_panel_fill(&dark),
            UiThemeColors::chrome_bar_fill(&dark),
            UiThemeColors::sidebar_fill(&dark),
            UiThemeColors::nav_item_fill(&dark, false),
            UiThemeColors::nav_item_fill(&dark, true),
            UiThemeColors::navigation_tile_fill(&dark, false, true).unwrap(),
            UiThemeColors::navigation_tile_fill(&dark, true, false).unwrap(),
            UiThemeColors::navigation_tile_fill(&dark, true, true).unwrap(),
            UiThemeColors::table_row_fill(&dark, false, true).unwrap(),
            UiThemeColors::table_row_fill(&dark, true, false).unwrap(),
            UiThemeColors::table_row_fill(&dark, true, true).unwrap(),
            UiThemeColors::subtle_card_fill(&dark),
            UiThemeColors::subtle_hover_fill(&dark),
            UiThemeColors::input_bg_fill(&dark),
            UiThemeColors::chip_fills(&dark).0,
            UiThemeColors::chip_fills(&dark).1,
            UiThemeColors::chip_fills(&dark).2,
            UiThemeColors::tag_segment_fills(&dark).0,
            UiThemeColors::tag_segment_fills(&dark).1,
        ] {
            assert!(
                luma(color) < 100,
                "dark mode surface fill {color:?} is too bright (luma {})",
                luma(color)
            );
        }

        assert!(
            luma(UiThemeColors::primary_ink(&dark)) > 120,
            "dark mode text ink should be bright"
        );
        assert!(
            luma(UiThemeColors::link_text_color(&dark)) > 140,
            "dark mode link text should be bright"
        );
        assert!(
            luma(UiThemeColors::navigation_tile_fill(&light, true, false).unwrap()) > 200,
            "light mode navigation tile remains light"
        );
    }
}
