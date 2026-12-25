use eframe::egui::FontFamily;
use eframe::egui::FontId;
use eframe::egui::Style;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use facet::Facet;
use std::sync::Arc;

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
    /// Named `egui` font family used for proportional theme fonts with bundled fallbacks.
    pub const PROPORTIONAL_FAMILY_NAME: &'static str = "theme-proportional";
    /// Named `egui` font family used for heading theme fonts with proportional and bundled fallbacks.
    pub const HEADING_FAMILY_NAME: &'static str = "theme-heading";
    /// Named `egui` font family used for monospace theme fonts with bundled fallbacks.
    pub const MONOSPACE_FAMILY_NAME: &'static str = "theme-monospace";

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

    #[must_use]
    pub fn theme_proportional_family() -> FontFamily {
        FontFamily::Name(Arc::from(Self::PROPORTIONAL_FAMILY_NAME))
    }

    #[must_use]
    pub fn theme_heading_family() -> FontFamily {
        FontFamily::Name(Arc::from(Self::HEADING_FAMILY_NAME))
    }

    #[must_use]
    pub fn theme_monospace_family() -> FontFamily {
        FontFamily::Name(Arc::from(Self::MONOSPACE_FAMILY_NAME))
    }

    /// Normalize a configured font hint by trimming whitespace and treating blank strings as unset.
    #[must_use]
    pub fn normalize_font_name(name: Option<&str>) -> Option<String> {
        let trimmed = name?.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// Return the normalized `(proportional, heading, monospace)` cache key for this typography.
    #[must_use]
    pub fn normalized_font_names(&self) -> (Option<String>, Option<String>, Option<String>) {
        (
            Self::normalize_font_name(self.proportional_font.as_deref()),
            Self::normalize_font_name(self.heading_font.as_deref()),
            Self::normalize_font_name(self.monospace_font.as_deref()),
        )
    }

    /// Resolved `egui` font family for `Body`, `Small`, and `Button` text styles.
    #[must_use]
    pub fn proportional_family(&self) -> FontFamily {
        if Self::normalize_font_name(self.proportional_font.as_deref()).is_some() {
            Self::theme_proportional_family()
        } else {
            FontFamily::Proportional
        }
    }

    /// Resolved `egui` font family for `Heading` text styles, inheriting `proportional_font`
    /// when `heading_font` is unset.
    #[must_use]
    pub fn heading_family(&self) -> FontFamily {
        if Self::normalize_font_name(self.heading_font.as_deref()).is_some()
            || Self::normalize_font_name(self.proportional_font.as_deref()).is_some()
        {
            Self::theme_heading_family()
        } else {
            FontFamily::Proportional
        }
    }

    /// Resolved `egui` font family for `Monospace` text styles.
    #[must_use]
    pub fn monospace_family(&self) -> FontFamily {
        if Self::normalize_font_name(self.monospace_font.as_deref()).is_some() {
            Self::theme_monospace_family()
        } else {
            FontFamily::Monospace
        }
    }

    /// Apply clamped font sizes and resolved theme font families to `style`.
    pub fn apply_to_style(&self, style: &mut Style) {
        self.apply_with_families(
            style,
            self.proportional_family(),
            self.heading_family(),
            self.monospace_family(),
        );
    }

    /// Apply typography to `ui.style_mut()`, safely falling back to built-in families on a
    /// bootstrap frame if named theme font families have not yet been committed to `egui`'s atlas.
    pub fn apply_to_ui_style(&self, ui: &mut Ui) {
        let desired_proportional = self.proportional_family();
        let desired_heading = self.heading_family();
        let desired_monospace = self.monospace_family();
        let (proportional, heading, monospace, missing_family) = ui.fonts_mut(|fonts| {
            let families = &fonts.definitions().families;
            let resolve = |desired: FontFamily, fallback: FontFamily| {
                if families.contains_key(&desired) {
                    (desired, false)
                } else {
                    (fallback, true)
                }
            };
            let (p, mp) = resolve(desired_proportional, FontFamily::Proportional);
            let (h, mh) = resolve(desired_heading, FontFamily::Proportional);
            let (m, mm) = resolve(desired_monospace, FontFamily::Monospace);
            (p, h, m, mp || mh || mm)
        });
        if missing_family {
            ui.ctx().request_repaint();
        }
        self.apply_with_families(ui.style_mut(), proportional, heading, monospace);
    }

    fn apply_with_families(
        &self,
        style: &mut Style,
        proportional_family: FontFamily,
        heading_family: FontFamily,
        monospace_family: FontFamily,
    ) {
        let body = self.body_size.clamp(10.0, 26.0);
        let small = self.small_size.clamp(9.0, 22.0);
        let button = self.button_size.clamp(10.0, 26.0);
        let heading = self.heading_size.clamp(14.0, 36.0);
        let monospace = self.monospace_size.clamp(10.0, 26.0);
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(body, proportional_family.clone()),
        );
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(small, proportional_family.clone()),
        );
        style
            .text_styles
            .insert(TextStyle::Button, FontId::new(button, proportional_family));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::new(heading, heading_family));
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(monospace, monospace_family),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_typography_uses_builtin_families_and_clamps_sizes() {
        let typography = ShellThemeTypography {
            body_size: 4.0,
            small_size: 99.0,
            button_size: 15.0,
            heading_size: 60.0,
            monospace_size: 2.0,
            ..ShellThemeTypography::default()
        };
        let mut style = Style::default();
        typography.apply_to_style(&mut style);
        assert_eq!(
            style.text_styles.get(&TextStyle::Body),
            Some(&FontId::proportional(10.0))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Small),
            Some(&FontId::proportional(22.0))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Button),
            Some(&FontId::proportional(15.0))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Heading),
            Some(&FontId::proportional(36.0))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Monospace),
            Some(&FontId::monospace(10.0))
        );
    }

    #[test]
    fn configured_font_families_wire_named_theme_families_and_heading_inheritance() {
        let slate = ShellThemeTypography::teamy_slate();
        let mut style = Style::default();
        slate.apply_to_style(&mut style);
        assert_eq!(
            style.text_styles.get(&TextStyle::Body),
            Some(&FontId::new(
                15.0,
                ShellThemeTypography::theme_proportional_family()
            ))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Small),
            Some(&FontId::new(
                13.0,
                ShellThemeTypography::theme_proportional_family()
            ))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Button),
            Some(&FontId::new(
                14.0,
                ShellThemeTypography::theme_proportional_family()
            ))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Heading),
            Some(&FontId::new(
                21.0,
                ShellThemeTypography::theme_heading_family()
            ))
        );
        assert_eq!(
            style.text_styles.get(&TextStyle::Monospace),
            Some(&FontId::new(
                14.0,
                ShellThemeTypography::theme_monospace_family()
            ))
        );

        // When only proportional_font is set, Heading still uses theme-heading so it
        // inherits proportional_font rather than dropping back to Allo Variable.
        let proportional_only = ShellThemeTypography {
            proportional_font: Some("  Segoe UI  ".to_owned()),
            heading_font: Some("   ".to_owned()),
            monospace_font: None,
            ..ShellThemeTypography::default()
        };
        assert_eq!(
            proportional_only.proportional_family(),
            ShellThemeTypography::theme_proportional_family()
        );
        assert_eq!(
            proportional_only.heading_family(),
            ShellThemeTypography::theme_heading_family()
        );
        assert_eq!(proportional_only.monospace_family(), FontFamily::Monospace);
    }
}
