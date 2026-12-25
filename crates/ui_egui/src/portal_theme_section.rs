/// Sub-sections displayed inside Cloud Terrastodon's Theme settings page.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum PortalThemeSection {
    /// Shared Teamy theme presets, global/app/window cascade, and custom theme gallery.
    #[default]
    Themes,
    /// Light/Dark/System quick override, locale cascade, and chrome visibility controls.
    Appearance,
}

impl PortalThemeSection {
    pub const ALL: [Self; 2] = [Self::Themes, Self::Appearance];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Themes => "Themes & presets",
            Self::Appearance => "Mode, language & chrome",
        }
    }
}
