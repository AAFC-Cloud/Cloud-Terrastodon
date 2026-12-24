use eframe::egui::FontId;
use eframe::egui::Style;
use eframe::egui::TextStyle;
use facet::Facet;

/// Typography sizing and optional font family hints carried by a shell theme resource.
#[derive(Clone, Debug, PartialEq, Facet)]
pub struct ShellThemeTypography {
    #[facet(default)]
    pub proportional_font: Option<String>,
    #[facet(default)]
    pub heading_font: Option<String>,
    #[facet(default)]
    pub monospace_font: Option<String>,
    #[facet(default = 14.0)]
    pub body_size: f32,
    #[facet(default = 12.0)]
    pub small_size: f32,
    #[facet(default = 14.0)]
    pub button_size: f32,
    #[facet(default = 20.0)]
    pub heading_size: f32,
    #[facet(default = 14.0)]
    pub monospace_size: f32,
}

impl Default for ShellThemeTypography {
    fn default() -> Self {
        Self {
            proportional_font: None,
            heading_font: None,
            monospace_font: None,
            body_size: 14.0,
            small_size: 12.0,
            button_size: 14.0,
            heading_size: 20.0,
            monospace_size: 14.0,
        }
    }
}

impl ShellThemeTypography {
    #[must_use]
    pub fn teamy_slate() -> Self {
        Self {
            proportional_font: Some("Segoe UI".to_owned()),
            heading_font: Some("Segoe UI Semibold".to_owned()),
            monospace_font: Some("Consolas".to_owned()),
            body_size: 15.0,
            small_size: 13.0,
            button_size: 14.0,
            heading_size: 21.0,
            monospace_size: 14.0,
        }
    }

    pub fn apply_to_style(&self, style: &mut Style) {
        let body = self.body_size.clamp(10.0, 26.0);
        let small = self.small_size.clamp(9.0, 22.0);
        let button = self.button_size.clamp(10.0, 26.0);
        let heading = self.heading_size.clamp(14.0, 36.0);
        let monospace = self.monospace_size.clamp(10.0, 26.0);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(body));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(small));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(button));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(heading));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(monospace));
    }
}
