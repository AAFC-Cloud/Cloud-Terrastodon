use crate::shell_theme_geometry::ShellThemeGeometry;
use crate::shell_theme_id::ShellThemeId;
use crate::shell_theme_palette::ShellThemePalette;
use crate::shell_theme_typography::ShellThemeTypography;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Visuals;
use facet::Facet;

/// First-class inspectable and forkable theme resource shared across Teamy desktop shell apps.
#[derive(Clone, Debug, PartialEq, Facet)]
pub struct ShellThemeResource {
    #[facet(default = 1)]
    pub schema_version: u32,
    pub id: ShellThemeId,
    pub name: String,
    #[facet(default)]
    pub description: String,
    pub is_dark: bool,
    #[facet(default)]
    pub built_in: bool,
    #[facet(default)]
    pub base_preset: Option<ShellThemeId>,
    pub palette: ShellThemePalette,
    #[facet(default)]
    pub typography: ShellThemeTypography,
    #[facet(default)]
    pub geometry: ShellThemeGeometry,
}

impl ShellThemeResource {
    pub const SCHEMA_VERSION: u32 = 1;

    #[must_use]
    pub fn azure_light() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            id: ShellThemeId::azure_light(),
            name: "Azure Portal Light".to_owned(),
            description: "Crisp light canvas, pale slate chrome, Azure blue accent, and high-contrast light syntax tokens.".to_owned(),
            is_dark: false,
            built_in: true,
            base_preset: None,
            palette: ShellThemePalette::azure_light(),
            typography: ShellThemeTypography::default(),
            geometry: ShellThemeGeometry::default(),
        }
    }

    #[must_use]
    pub fn azure_dark() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            id: ShellThemeId::azure_dark(),
            name: "Azure Portal Dark".to_owned(),
            description:
                "Neutral dark canvas and chrome with Azure blue accents matching Cloud Terrastodon."
                    .to_owned(),
            is_dark: true,
            built_in: true,
            base_preset: None,
            palette: ShellThemePalette::azure_dark(),
            typography: ShellThemeTypography::default(),
            geometry: ShellThemeGeometry::default(),
        }
    }

    #[must_use]
    pub fn teamy_slate() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            id: ShellThemeId::teamy_slate(),
            name: "Teamy Slate".to_owned(),
            description:
                "Deep slate surfaces with mint accents and soft pastel syntax highlighting."
                    .to_owned(),
            is_dark: true,
            built_in: true,
            base_preset: None,
            palette: ShellThemePalette::teamy_slate(),
            typography: ShellThemeTypography::teamy_slate(),
            geometry: ShellThemeGeometry::teamy_slate(),
        }
    }

    #[must_use]
    pub fn high_contrast_dark() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            id: ShellThemeId::high_contrast_dark(),
            name: "High Contrast Dark".to_owned(),
            description: "Pure black canvas with crisp borders and vivid accessible accents."
                .to_owned(),
            is_dark: true,
            built_in: true,
            base_preset: None,
            palette: ShellThemePalette::high_contrast_dark(),
            typography: ShellThemeTypography::default(),
            geometry: ShellThemeGeometry::high_contrast(),
        }
    }

    #[must_use]
    pub fn built_in_presets() -> Vec<Self> {
        vec![
            Self::azure_light(),
            Self::azure_dark(),
            Self::teamy_slate(),
            Self::high_contrast_dark(),
        ]
    }

    #[must_use]
    pub fn built_in(id: &ShellThemeId) -> Option<Self> {
        match id.as_str() {
            ShellThemeId::AZURE_LIGHT_SLUG => Some(Self::azure_light()),
            ShellThemeId::AZURE_DARK_SLUG => Some(Self::azure_dark()),
            ShellThemeId::TEAMY_SLATE_SLUG => Some(Self::teamy_slate()),
            ShellThemeId::HIGH_CONTRAST_DARK_SLUG => Some(Self::high_contrast_dark()),
            _ => None,
        }
    }

    /// Create an editable custom copy derived from this theme resource.
    #[must_use]
    pub fn fork(&self, new_id: ShellThemeId, new_name: String) -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            id: new_id,
            name: new_name,
            description: format!("Custom theme forked from {}.", self.name),
            is_dark: self.is_dark,
            built_in: false,
            base_preset: Some(self.id.clone()),
            palette: self.palette,
            typography: self.typography.clone(),
            geometry: self.geometry,
        }
    }

    /// Convert this theme resource into an `egui::Visuals` instance used by `PortalShell`.
    #[must_use]
    pub fn to_visuals(&self) -> Visuals {
        let p = self.palette;
        let mut visuals = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.dark_mode = self.is_dark;
        visuals.panel_fill = p.canvas_color();
        visuals.window_fill = p.surface_color();
        visuals.window_stroke = Stroke::new(1.0, p.line_color());
        visuals.window_corner_radius = self.geometry.window_corner_radius.into();
        visuals.extreme_bg_color = p.input_bg_color();
        visuals.faint_bg_color = p.subtle_card_color();
        visuals.text_edit_bg_color = Some(p.input_bg_color());
        visuals.code_bg_color = p.surface_color();
        visuals.warn_fg_color = p.warning_color();
        visuals.error_fg_color = p.error_color();
        visuals.hyperlink_color = p.link_color();
        visuals.override_text_color = Some(p.text_color());
        visuals.selection.bg_fill = p.selected_color();
        visuals.selection.stroke = Stroke::new(1.2, p.accent_color());

        let radius = self.geometry.widget_corner_radius.into();
        let w = &mut visuals.widgets;
        w.noninteractive.bg_fill = p.canvas_color();
        w.noninteractive.weak_bg_fill = p.surface_color();
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.line_color());
        w.noninteractive.fg_stroke = Stroke::new(1.0, p.text_color());
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = p.surface_color();
        w.inactive.weak_bg_fill = p.surface_color();
        w.inactive.bg_stroke = Stroke::new(1.0, p.line_color());
        w.inactive.fg_stroke = Stroke::new(1.1, p.text_color());
        w.inactive.corner_radius = radius;
        w.inactive.expansion = 0.0;

        w.hovered.bg_fill = p.hover_color();
        w.hovered.weak_bg_fill = p.hover_color();
        w.hovered.bg_stroke = Stroke::new(1.0, p.outline_color());
        w.hovered.fg_stroke = Stroke::new(1.2, p.text_color());
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = p.selected_color();
        w.active.weak_bg_fill = p.selected_color();
        w.active.bg_stroke = Stroke::new(1.2, p.accent_color());
        w.active.fg_stroke = Stroke::new(1.3, p.text_color());
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;

        w.open.bg_fill = p.selected_color();
        w.open.weak_bg_fill = p.selected_color();
        w.open.bg_stroke = Stroke::new(1.2, p.accent_color());
        w.open.fg_stroke = Stroke::new(1.2, p.text_color());
        w.open.corner_radius = radius;
        w.open.expansion = 0.0;

        visuals
    }

    #[must_use]
    pub fn active_storage_id() -> Id {
        Id::new("shell-active-theme-resource-v1")
    }

    /// Store the active resolved theme for the currently rendering window in egui temp data.
    pub fn install_active(ctx: &Context, theme: Self) {
        ctx.data_mut(|data| data.insert_temp(Self::active_storage_id(), theme));
    }

    /// Read the active resolved theme installed for the current window, or fall back to
    /// Azure Portal Light/Dark matching `ui.visuals().dark_mode`.
    #[must_use]
    pub fn active(ui: &Ui) -> Self {
        Self::active_from_ctx(ui.ctx()).unwrap_or_else(|| {
            if ui.visuals().dark_mode {
                Self::azure_dark()
            } else {
                Self::azure_light()
            }
        })
    }

    #[must_use]
    pub fn active_from_ctx(ctx: &Context) -> Option<Self> {
        ctx.data(|data| data.get_temp::<Self>(Self::active_storage_id()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_themes_roundtrip_json_and_fork_cleanly() -> eyre::Result<()> {
        let slate = ShellThemeResource::teamy_slate();
        let forked = slate.fork("my-slate".parse()?, "My Slate".to_owned());
        assert!(!forked.built_in);
        assert_eq!(forked.base_preset, Some(ShellThemeId::teamy_slate()));
        let json = facet_json::to_string(&forked)?;
        let decoded: ShellThemeResource = facet_json::from_str(&json)?;
        assert_eq!(decoded, forked);
        assert!(decoded.to_visuals().dark_mode);
        assert!(!ShellThemeResource::azure_light().to_visuals().dark_mode);
        Ok(())
    }
}
