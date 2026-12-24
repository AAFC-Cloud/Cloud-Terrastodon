use crate::ui_rgb_color::UiRgbColor;
use eframe::egui::Color32;
use facet::Facet;

/// Complete semantic color palette for a shell theme resource: surfaces,
/// borders, text, accents, diff gutters, status indicators, and syntax roles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
pub struct ShellThemePalette {
    // Surfaces
    pub canvas: UiRgbColor,
    pub chrome_bar: UiRgbColor,
    pub sidebar: UiRgbColor,
    pub surface: UiRgbColor,
    pub hover: UiRgbColor,
    pub selected: UiRgbColor,
    pub input_bg: UiRgbColor,
    pub subtle_card: UiRgbColor,

    // Borders & hairlines
    pub line: UiRgbColor,
    pub outline: UiRgbColor,

    // Text & accents
    pub text: UiRgbColor,
    pub muted: UiRgbColor,
    pub accent: UiRgbColor,
    pub accent_ink: UiRgbColor,
    pub link: UiRgbColor,

    // Status & diffs
    pub warning: UiRgbColor,
    pub error: UiRgbColor,
    pub added: UiRgbColor,
    pub added_fill: UiRgbColor,
    pub added_edit: UiRgbColor,
    pub removed: UiRgbColor,
    pub removed_fill: UiRgbColor,
    pub removed_edit: UiRgbColor,

    // Syntax highlighting tokens
    pub syntax_comment: UiRgbColor,
    pub syntax_keyword: UiRgbColor,
    pub syntax_type: UiRgbColor,
    pub syntax_function: UiRgbColor,
    pub syntax_attribute: UiRgbColor,
    pub syntax_literal: UiRgbColor,
    pub syntax_number: UiRgbColor,
    pub syntax_field: UiRgbColor,
    pub syntax_heading: UiRgbColor,
    pub syntax_template: UiRgbColor,
    pub syntax_template_argument: UiRgbColor,
}

impl ShellThemePalette {
    /// Crisp Azure-inspired light palette with high-contrast dark syntax ink.
    #[must_use]
    pub const fn azure_light() -> Self {
        Self {
            canvas: UiRgbColor::new(255, 255, 255),
            chrome_bar: UiRgbColor::new(245, 248, 251),
            sidebar: UiRgbColor::new(250, 250, 250),
            surface: UiRgbColor::new(243, 246, 250),
            hover: UiRgbColor::new(233, 240, 248),
            selected: UiRgbColor::new(219, 236, 250),
            input_bg: UiRgbColor::new(255, 255, 255),
            subtle_card: UiRgbColor::new(246, 249, 252),

            line: UiRgbColor::new(214, 218, 224),
            outline: UiRgbColor::new(150, 158, 168),

            text: UiRgbColor::new(32, 36, 42),
            muted: UiRgbColor::new(96, 105, 117),
            accent: UiRgbColor::new(0, 120, 212),
            accent_ink: UiRgbColor::new(255, 255, 255),
            link: UiRgbColor::new(0, 95, 184),

            warning: UiRgbColor::new(154, 96, 0),
            error: UiRgbColor::new(196, 43, 28),
            added: UiRgbColor::new(16, 124, 65),
            added_fill: UiRgbColor::new(230, 247, 236),
            added_edit: UiRgbColor::new(186, 234, 203),
            removed: UiRgbColor::new(196, 43, 28),
            removed_fill: UiRgbColor::new(253, 236, 238),
            removed_edit: UiRgbColor::new(246, 198, 204),

            syntax_comment: UiRgbColor::new(92, 112, 102),
            syntax_keyword: UiRgbColor::new(124, 38, 176),
            syntax_type: UiRgbColor::new(13, 122, 118),
            syntax_function: UiRgbColor::new(0, 90, 179),
            syntax_attribute: UiRgbColor::new(148, 86, 0),
            syntax_literal: UiRgbColor::new(17, 114, 52),
            syntax_number: UiRgbColor::new(178, 67, 25),
            syntax_field: UiRgbColor::new(18, 78, 148),
            syntax_heading: UiRgbColor::new(0, 90, 179),
            syntax_template: UiRgbColor::new(156, 78, 0),
            syntax_template_argument: UiRgbColor::new(102, 82, 58),
        }
    }

    /// Neutral Azure Portal dark palette matching Cloud Terrastodon's dark mode,
    /// using one unified cool-neutral hue family across canvas, rails, and chrome.
    #[must_use]
    pub const fn azure_dark() -> Self {
        Self {
            canvas: UiRgbColor::new(22, 25, 30),
            chrome_bar: UiRgbColor::new(27, 31, 37),
            sidebar: UiRgbColor::new(20, 23, 28),
            surface: UiRgbColor::new(33, 38, 45),
            hover: UiRgbColor::new(41, 47, 56),
            selected: UiRgbColor::new(31, 56, 82),
            input_bg: UiRgbColor::new(16, 19, 23),
            subtle_card: UiRgbColor::new(27, 31, 37),

            line: UiRgbColor::new(56, 62, 70),
            outline: UiRgbColor::new(86, 94, 106),

            text: UiRgbColor::new(235, 240, 246),
            muted: UiRgbColor::new(158, 168, 182),
            accent: UiRgbColor::new(0, 120, 212),
            accent_ink: UiRgbColor::new(255, 255, 255),
            link: UiRgbColor::new(100, 181, 246),

            warning: UiRgbColor::new(255, 198, 111),
            error: UiRgbColor::new(255, 148, 144),
            added: UiRgbColor::new(92, 212, 145),
            added_fill: UiRgbColor::new(25, 56, 47),
            added_edit: UiRgbColor::new(25, 91, 65),
            removed: UiRgbColor::new(255, 148, 144),
            removed_fill: UiRgbColor::new(59, 33, 40),
            removed_edit: UiRgbColor::new(115, 47, 59),

            syntax_comment: UiRgbColor::new(146, 168, 178),
            syntax_keyword: UiRgbColor::new(206, 162, 255),
            syntax_type: UiRgbColor::new(92, 214, 200),
            syntax_function: UiRgbColor::new(124, 192, 255),
            syntax_attribute: UiRgbColor::new(255, 202, 128),
            syntax_literal: UiRgbColor::new(186, 222, 142),
            syntax_number: UiRgbColor::new(255, 172, 140),
            syntax_field: UiRgbColor::new(168, 200, 248),
            syntax_heading: UiRgbColor::new(124, 192, 255),
            syntax_template: UiRgbColor::new(245, 182, 115),
            syntax_template_argument: UiRgbColor::new(198, 187, 173),
        }
    }

    /// Teamy Git's deep slate and mint palette preserved as a first-class preset.
    #[must_use]
    pub const fn teamy_slate() -> Self {
        Self {
            canvas: UiRgbColor::new(21, 26, 34),
            chrome_bar: UiRgbColor::new(15, 20, 27),
            sidebar: UiRgbColor::new(15, 20, 27),
            surface: UiRgbColor::new(30, 37, 48),
            hover: UiRgbColor::new(41, 52, 66),
            selected: UiRgbColor::new(24, 59, 59),
            input_bg: UiRgbColor::new(15, 20, 27),
            subtle_card: UiRgbColor::new(30, 37, 48),

            line: UiRgbColor::new(49, 61, 75),
            outline: UiRgbColor::new(74, 91, 110),

            text: UiRgbColor::new(238, 243, 249),
            muted: UiRgbColor::new(163, 178, 197),
            accent: UiRgbColor::new(86, 222, 188),
            accent_ink: UiRgbColor::new(7, 37, 34),
            link: UiRgbColor::new(86, 222, 188),

            warning: UiRgbColor::new(255, 198, 111),
            error: UiRgbColor::new(255, 148, 144),
            added: UiRgbColor::new(92, 212, 145),
            added_fill: UiRgbColor::new(25, 56, 47),
            added_edit: UiRgbColor::new(25, 91, 65),
            removed: UiRgbColor::new(255, 148, 144),
            removed_fill: UiRgbColor::new(59, 33, 40),
            removed_edit: UiRgbColor::new(115, 47, 59),

            syntax_comment: UiRgbColor::new(159, 181, 190),
            syntax_keyword: UiRgbColor::new(219, 173, 255),
            syntax_type: UiRgbColor::new(107, 225, 210),
            syntax_function: UiRgbColor::new(131, 197, 255),
            syntax_attribute: UiRgbColor::new(255, 205, 133),
            syntax_literal: UiRgbColor::new(199, 226, 148),
            syntax_number: UiRgbColor::new(255, 175, 145),
            syntax_field: UiRgbColor::new(175, 204, 250),
            syntax_heading: UiRgbColor::new(131, 197, 255),
            syntax_template: UiRgbColor::new(245, 182, 115),
            syntax_template_argument: UiRgbColor::new(198, 187, 173),
        }
    }

    /// Pure-black high-contrast dark palette with vivid borders and ink.
    #[must_use]
    pub const fn high_contrast_dark() -> Self {
        Self {
            canvas: UiRgbColor::new(0, 0, 0),
            chrome_bar: UiRgbColor::new(10, 10, 14),
            sidebar: UiRgbColor::new(8, 8, 12),
            surface: UiRgbColor::new(18, 20, 26),
            hover: UiRgbColor::new(36, 42, 54),
            selected: UiRgbColor::new(12, 68, 96),
            input_bg: UiRgbColor::new(0, 0, 0),
            subtle_card: UiRgbColor::new(14, 16, 20),

            line: UiRgbColor::new(130, 140, 155),
            outline: UiRgbColor::new(215, 225, 238),

            text: UiRgbColor::new(255, 255, 255),
            muted: UiRgbColor::new(205, 214, 224),
            accent: UiRgbColor::new(26, 235, 255),
            accent_ink: UiRgbColor::new(0, 0, 0),
            link: UiRgbColor::new(26, 235, 255),

            warning: UiRgbColor::new(255, 232, 72),
            error: UiRgbColor::new(255, 120, 120),
            added: UiRgbColor::new(63, 242, 63),
            added_fill: UiRgbColor::new(0, 56, 18),
            added_edit: UiRgbColor::new(0, 102, 34),
            removed: UiRgbColor::new(255, 120, 120),
            removed_fill: UiRgbColor::new(72, 8, 16),
            removed_edit: UiRgbColor::new(134, 18, 32),

            syntax_comment: UiRgbColor::new(178, 216, 178),
            syntax_keyword: UiRgbColor::new(236, 172, 255),
            syntax_type: UiRgbColor::new(98, 245, 235),
            syntax_function: UiRgbColor::new(132, 214, 255),
            syntax_attribute: UiRgbColor::new(255, 226, 112),
            syntax_literal: UiRgbColor::new(166, 248, 144),
            syntax_number: UiRgbColor::new(255, 192, 134),
            syntax_field: UiRgbColor::new(178, 224, 255),
            syntax_heading: UiRgbColor::new(132, 214, 255),
            syntax_template: UiRgbColor::new(255, 206, 98),
            syntax_template_argument: UiRgbColor::new(230, 220, 204),
        }
    }

    #[must_use]
    pub const fn canvas_color(self) -> Color32 {
        self.canvas.to_color32()
    }

    #[must_use]
    pub const fn chrome_bar_color(self) -> Color32 {
        self.chrome_bar.to_color32()
    }

    #[must_use]
    pub const fn sidebar_color(self) -> Color32 {
        self.sidebar.to_color32()
    }

    #[must_use]
    pub const fn surface_color(self) -> Color32 {
        self.surface.to_color32()
    }

    #[must_use]
    pub const fn hover_color(self) -> Color32 {
        self.hover.to_color32()
    }

    #[must_use]
    pub const fn selected_color(self) -> Color32 {
        self.selected.to_color32()
    }

    #[must_use]
    pub const fn input_bg_color(self) -> Color32 {
        self.input_bg.to_color32()
    }

    #[must_use]
    pub const fn subtle_card_color(self) -> Color32 {
        self.subtle_card.to_color32()
    }

    #[must_use]
    pub const fn line_color(self) -> Color32 {
        self.line.to_color32()
    }

    #[must_use]
    pub const fn outline_color(self) -> Color32 {
        self.outline.to_color32()
    }

    #[must_use]
    pub const fn text_color(self) -> Color32 {
        self.text.to_color32()
    }

    #[must_use]
    pub const fn muted_color(self) -> Color32 {
        self.muted.to_color32()
    }

    #[must_use]
    pub const fn accent_color(self) -> Color32 {
        self.accent.to_color32()
    }

    #[must_use]
    pub const fn accent_ink_color(self) -> Color32 {
        self.accent_ink.to_color32()
    }

    #[must_use]
    pub const fn link_color(self) -> Color32 {
        self.link.to_color32()
    }

    #[must_use]
    pub const fn warning_color(self) -> Color32 {
        self.warning.to_color32()
    }

    #[must_use]
    pub const fn error_color(self) -> Color32 {
        self.error.to_color32()
    }

    #[must_use]
    pub const fn added_color(self) -> Color32 {
        self.added.to_color32()
    }

    #[must_use]
    pub const fn added_fill_color(self) -> Color32 {
        self.added_fill.to_color32()
    }

    #[must_use]
    pub const fn added_edit_color(self) -> Color32 {
        self.added_edit.to_color32()
    }

    #[must_use]
    pub const fn removed_color(self) -> Color32 {
        self.removed.to_color32()
    }

    #[must_use]
    pub const fn removed_fill_color(self) -> Color32 {
        self.removed_fill.to_color32()
    }

    #[must_use]
    pub const fn removed_edit_color(self) -> Color32 {
        self.removed_edit.to_color32()
    }
}

impl Default for ShellThemePalette {
    fn default() -> Self {
        Self::azure_light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(color: UiRgbColor) -> u16 {
        (u16::from(color.r) + u16::from(color.g) + u16::from(color.b)) / 3
    }

    #[test]
    fn light_and_dark_syntax_tokens_contrast_with_their_canvas() {
        let light = ShellThemePalette::azure_light();
        assert!(luma(light.canvas) > 240);
        for token in [
            light.text,
            light.syntax_comment,
            light.syntax_keyword,
            light.syntax_type,
            light.syntax_function,
            light.syntax_attribute,
            light.syntax_literal,
            light.syntax_number,
            light.syntax_field,
        ] {
            assert!(
                luma(token) < 130,
                "light syntax token {token} is too pale on a light canvas"
            );
        }

        for dark in [
            ShellThemePalette::azure_dark(),
            ShellThemePalette::teamy_slate(),
            ShellThemePalette::high_contrast_dark(),
        ] {
            assert!(luma(dark.canvas) < 40);
            for token in [
                dark.text,
                dark.syntax_comment,
                dark.syntax_keyword,
                dark.syntax_type,
                dark.syntax_function,
                dark.syntax_attribute,
                dark.syntax_literal,
                dark.syntax_number,
                dark.syntax_field,
            ] {
                assert!(
                    luma(token) > 130,
                    "dark syntax token {token} is too dim on a dark canvas"
                );
            }
        }
    }
}
