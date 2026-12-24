use crate::shell_theme_id::ShellThemeId;
use facet::Facet;

/// Whether a theme selection follows OS polarity (`Auto`) or pins one named theme resource.
#[derive(Clone, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum ShellThemeChoice {
    #[default]
    Auto,
    Preset(ShellThemeId),
}
