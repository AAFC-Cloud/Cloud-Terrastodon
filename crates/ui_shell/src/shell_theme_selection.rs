use crate::shell_theme_choice::ShellThemeChoice;
use crate::shell_theme_id::ShellThemeId;
use facet::Facet;

/// Theme selection policy supporting Auto (OS polarity mapped to configurable
/// preferred light and dark presets) or an explicit pinned preset.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct ShellThemeSelection {
    #[facet(default)]
    pub choice: ShellThemeChoice,
    #[facet(default = ShellThemeId::azure_light())]
    pub preferred_light: ShellThemeId,
    #[facet(default = ShellThemeId::azure_dark())]
    pub preferred_dark: ShellThemeId,
}

impl Default for ShellThemeSelection {
    fn default() -> Self {
        Self {
            choice: ShellThemeChoice::Auto,
            preferred_light: ShellThemeId::azure_light(),
            preferred_dark: ShellThemeId::azure_dark(),
        }
    }
}

impl ShellThemeSelection {
    #[must_use]
    pub fn pinned(id: ShellThemeId) -> Self {
        Self {
            choice: ShellThemeChoice::Preset(id),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn resolve_id(&self, system_dark: bool) -> &ShellThemeId {
        match &self.choice {
            ShellThemeChoice::Auto => {
                if system_dark {
                    &self.preferred_dark
                } else {
                    &self.preferred_light
                }
            }
            ShellThemeChoice::Preset(id) => id,
        }
    }

    #[must_use]
    pub fn summary(&self) -> String {
        match &self.choice {
            ShellThemeChoice::Auto => format!(
                "Auto (Light: {}, Dark: {})",
                self.preferred_light, self.preferred_dark
            ),
            ShellThemeChoice::Preset(id) => id.as_str().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_resolves_preferred_light_and_dark_presets() {
        let mut selection = ShellThemeSelection::default();
        assert_eq!(selection.resolve_id(false), &ShellThemeId::azure_light());
        assert_eq!(selection.resolve_id(true), &ShellThemeId::azure_dark());

        selection.preferred_dark = ShellThemeId::teamy_slate();
        assert_eq!(selection.resolve_id(true), &ShellThemeId::teamy_slate());

        let pinned = ShellThemeSelection::pinned(ShellThemeId::high_contrast_dark());
        assert_eq!(
            pinned.resolve_id(false),
            &ShellThemeId::high_contrast_dark()
        );
        assert_eq!(pinned.resolve_id(true), &ShellThemeId::high_contrast_dark());
    }
}
