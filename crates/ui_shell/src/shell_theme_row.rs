use crate::shell_theme_resource::ShellThemeResource;
use crate::shell_theme_selection::ShellThemeSelection;
use facet::Facet;

/// Flattened, Facet-reflected table row for the shared `Themes` inventory view.
#[derive(Clone, Debug, Eq, PartialEq, Facet)]
pub struct ShellThemeRow {
    pub id: String,
    pub name: String,
    pub polarity: String,
    pub source: String,
    pub role: String,
    pub description: String,
}

impl ShellThemeRow {
    #[must_use]
    pub fn from_resource(
        theme: &ShellThemeResource,
        active_id: &str,
        global: &ShellThemeSelection,
    ) -> Self {
        let mut roles = Vec::new();
        if theme.id.as_str() == active_id {
            roles.push("Active");
        }
        if global.preferred_light == theme.id {
            roles.push("Auto light");
        }
        if global.preferred_dark == theme.id {
            roles.push("Auto dark");
        }
        Self {
            id: theme.id.as_str().to_owned(),
            name: theme.name.clone(),
            polarity: if theme.is_dark {
                "Dark".to_owned()
            } else {
                "Light".to_owned()
            },
            source: if theme.built_in {
                "Built-in".to_owned()
            } else {
                "Custom".to_owned()
            },
            role: if roles.is_empty() {
                "—".to_owned()
            } else {
                roles.join(" · ")
            },
            description: theme.description.clone(),
        }
    }
}
