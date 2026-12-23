use crate::inheritance::Inheritance;
use crate::locale::Locale;
use crate::ui_chat_palette_override::UiChatPaletteOverride;
use crate::ui_element_visibility::UiElementVisibility;
use crate::ui_theme_mode::UiThemeMode;
use facet::Facet;
use std::collections::BTreeMap;

/// Structured patch sent over [`cloud_terrastodon_shell::WindowAction::UiPreferences`]
/// to update appearance, locale, bubble colors, or action-surface visibility.
#[derive(Clone, Debug, Default, Eq, PartialEq, Facet)]
pub struct UiAppearancePatch {
    /// Set global theme mode.
    #[facet(default)]
    pub theme: Option<UiThemeMode>,
    /// Set or clear a per-window theme override (`window_id -> Inherit|Override`).
    #[facet(default)]
    pub window_theme: Option<(u64, Inheritance<UiThemeMode>)>,
    /// Set global display locale.
    #[facet(default)]
    pub locale: Option<Locale>,
    /// Set or clear a per-window locale override.
    #[facet(default)]
    pub window_locale: Option<(u64, Inheritance<Locale>)>,
    /// Set or clear a per-tab locale override.
    #[facet(default)]
    pub tab_locale: Option<(u64, Inheritance<Locale>)>,
    /// Replace chat bubble color overrides when present.
    #[facet(default)]
    pub chat_palette: Option<UiChatPaletteOverride>,
    /// Set global visibility overrides keyed by [`crate::ui_action_id::UiActionId::key`].
    #[facet(default)]
    pub surface_visibility: BTreeMap<String, UiElementVisibility>,
    /// Set per-window visibility overrides (`(window_id, action_key, Inherit|Override)`).
    #[facet(default)]
    pub window_surface_visibility: Vec<(u64, String, Inheritance<UiElementVisibility>)>,
    /// Set per-tab visibility overrides (`(tab_id, action_key, Inherit|Override)`).
    #[facet(default)]
    pub tab_surface_visibility: Vec<(u64, String, Inheritance<UiElementVisibility>)>,
}
