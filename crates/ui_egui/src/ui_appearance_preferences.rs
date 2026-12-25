use crate::inheritance::Inheritance;
use crate::locale::Locale;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use crate::ui_action_id::UiActionId;
use crate::ui_appearance_patch::UiAppearancePatch;
use crate::ui_appearance_scope::UiAppearanceScope;
use crate::ui_chat_palette_override::UiChatPaletteOverride;
use crate::ui_element_visibility::UiElementVisibility;
use crate::ui_strings::UiStrings;
use crate::ui_theme_mode::UiThemeMode;
use cloud_terrastodon_ui_shell::shell_appearance_preferences::ShellAppearancePreferences;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

/// Persisted declarative UI appearance preferences cascading across
/// `Global -> Window -> Split/Tab`.
///
/// Theme, locale, and surface visibility are stored through
/// [`ShellAppearancePreferences`] (`ui-appearance-preferences-v1`), while
/// Cloud Terrastodon's Agent Chat bubble palette persists under
/// `ui-chat-palette-override-v1` (migrating any legacy embedded palette).
#[derive(Clone, Debug, Default, Eq, PartialEq, Facet)]
pub struct UiAppearancePreferences {
    #[facet(default)]
    pub theme: UiThemeMode,
    #[facet(default)]
    pub window_themes: BTreeMap<u64, Inheritance<UiThemeMode>>,
    #[facet(default)]
    pub locale: Locale,
    #[facet(default)]
    pub window_locales: BTreeMap<u64, Inheritance<Locale>>,
    #[facet(default)]
    pub tab_locales: BTreeMap<u64, Inheritance<Locale>>,
    #[facet(default)]
    pub chat_palette: UiChatPaletteOverride,
    #[facet(default)]
    pub surface_visibility: BTreeMap<String, UiElementVisibility>,
    #[facet(default)]
    pub window_surface_visibility:
        BTreeMap<u64, BTreeMap<String, Inheritance<UiElementVisibility>>>,
    #[facet(default)]
    pub tab_surface_visibility: BTreeMap<u64, BTreeMap<String, Inheritance<UiElementVisibility>>>,
}

impl UiAppearancePreferences {
    fn chat_palette_id() -> Id {
        Id::new("ui-chat-palette-override-v1")
    }

    pub(crate) fn load(ctx: &Context) -> Self {
        let shell = ShellAppearancePreferences::load(ctx);
        let chat_palette = ctx.data_mut(|data| {
            let palette_id = Self::chat_palette_id();
            if let Some(current) = data.get_temp::<UiChatPaletteOverride>(palette_id) {
                return current;
            }
            let palette = data
                .get_persisted::<String>(palette_id)
                .and_then(
                    |text| match facet_json::from_str::<UiChatPaletteOverride>(&text) {
                        Ok(palette) => Some(palette),
                        Err(error) => {
                            tracing::warn!(%error, "Cannot restore chat palette overrides");
                            None
                        }
                    },
                )
                .or_else(|| {
                    // Preserve any chat palette written inside legacy `ui-appearance-preferences-v1`.
                    data.get_persisted::<String>(ShellAppearancePreferences::id())
                        .and_then(|text| facet_json::from_str::<Self>(&text).ok())
                        .map(|legacy| legacy.chat_palette)
                })
                .unwrap_or_default();
            data.insert_temp(palette_id, palette);
            palette
        });
        Self {
            theme: shell.theme,
            window_themes: shell.window_themes,
            locale: shell.locale,
            window_locales: shell.window_locales,
            tab_locales: shell.tab_locales,
            chat_palette,
            surface_visibility: shell.surface_visibility,
            window_surface_visibility: shell.window_surface_visibility,
            tab_surface_visibility: shell.tab_surface_visibility,
        }
    }

    pub(crate) fn save(ctx: &Context, prefs: &Self) {
        let existing = ShellAppearancePreferences::load(ctx);
        let app_theme = if prefs.theme != existing.theme {
            Inheritance::Inherit
        } else {
            existing.app_theme
        };
        let mut window_theme_selections = existing.window_theme_selections;
        for (&window_id, mode) in &prefs.window_themes {
            if existing.window_themes.get(&window_id) != Some(mode) {
                window_theme_selections.remove(&window_id);
            }
        }
        for &window_id in existing.window_themes.keys() {
            if !prefs.window_themes.contains_key(&window_id) {
                window_theme_selections.remove(&window_id);
            }
        }
        let shell = ShellAppearancePreferences {
            theme: prefs.theme,
            window_themes: prefs.window_themes.clone(),
            app_theme,
            window_theme_selections,
            locale: prefs.locale,
            window_locales: prefs.window_locales.clone(),
            tab_locales: prefs.tab_locales.clone(),
            surface_visibility: prefs.surface_visibility.clone(),
            window_surface_visibility: prefs.window_surface_visibility.clone(),
            tab_surface_visibility: prefs.tab_surface_visibility.clone(),
        };
        ShellAppearancePreferences::save(ctx, &shell);
        ctx.data_mut(|data| {
            let palette_id = Self::chat_palette_id();
            data.insert_temp(palette_id, prefs.chat_palette);
            match facet_json::to_string(&prefs.chat_palette) {
                Ok(text) => data.insert_persisted(palette_id, text),
                Err(error) => tracing::warn!(%error, "Cannot save chat palette overrides"),
            }
        });
        ctx.request_repaint();
    }

    pub(crate) fn edit(ui: &mut Ui, controls: impl FnOnce(&mut Self, &mut Ui)) {
        let previous = Self::load(ui.ctx());
        let mut prefs = previous.clone();
        controls(&mut prefs, ui);
        if prefs != previous {
            Self::save(ui.ctx(), &prefs);
        }
    }

    pub(crate) fn mutate(ctx: &Context, update: impl FnOnce(&mut Self)) {
        let previous = Self::load(ctx);
        let mut prefs = previous.clone();
        update(&mut prefs);
        if prefs != previous {
            Self::save(ctx, &prefs);
        }
    }

    /// Resolve effective theme for `window`, cascading `Global -> Window`.
    #[must_use]
    pub fn effective_theme(&self, window: PortalWindowId) -> UiThemeMode {
        self.window_themes
            .get(&window.0)
            .copied()
            .unwrap_or_default()
            .resolve(self.theme)
    }

    /// Resolve effective locale for `(window, tab)`, cascading `Global -> Window -> Tab`.
    #[must_use]
    pub(crate) fn effective_locale(
        &self,
        window: PortalWindowId,
        tab: Option<PortalTabId>,
    ) -> Locale {
        let window_layer = self
            .window_locales
            .get(&window.0)
            .copied()
            .unwrap_or_default();
        let tab_layer = tab
            .and_then(|id| self.tab_locales.get(&id.0).copied())
            .unwrap_or_default();
        Inheritance::resolve_cascade(self.locale, window_layer, tab_layer)
    }

    /// Convenience accessor for compiled strings at `(window, tab)`.
    #[must_use]
    pub(crate) fn strings(
        &self,
        window: PortalWindowId,
        tab: Option<PortalTabId>,
    ) -> &'static UiStrings {
        UiStrings::for_locale(self.effective_locale(window, tab))
    }

    /// Resolve effective action visibility across `Global -> Window -> Tab`,
    /// falling back to the legacy chrome booleans when no explicit surface entry exists yet.
    #[must_use]
    pub(crate) fn effective_visibility(
        &self,
        action: UiActionId,
        window: PortalWindowId,
        tab: Option<PortalTabId>,
        legacy_navigation: Option<&PortalNavigationPreferences>,
    ) -> UiElementVisibility {
        let key = action.key();
        let global = self
            .surface_visibility
            .get(key)
            .copied()
            .unwrap_or_else(|| {
                legacy_navigation
                    .and_then(|nav| nav.legacy_visibility_by_key(key))
                    .unwrap_or_else(|| action.default_visibility())
            });
        let window_layer = self
            .window_surface_visibility
            .get(&window.0)
            .and_then(|map| map.get(key).copied())
            .unwrap_or_default();
        let tab_layer = tab
            .and_then(|id| {
                self.tab_surface_visibility
                    .get(&id.0)
                    .and_then(|map| map.get(key).copied())
            })
            .unwrap_or_default();
        Inheritance::resolve_cascade(global, window_layer, tab_layer)
    }

    pub(crate) fn set_window_theme(
        &mut self,
        window: PortalWindowId,
        value: Inheritance<UiThemeMode>,
    ) {
        match value {
            Inheritance::Inherit => {
                self.window_themes.remove(&window.0);
            }
            Inheritance::Override(mode) => {
                self.window_themes
                    .insert(window.0, Inheritance::Override(mode));
            }
        }
    }

    pub(crate) fn set_locale(&mut self, scope: UiAppearanceScope, value: Inheritance<Locale>) {
        match scope {
            UiAppearanceScope::Global => {
                if let Inheritance::Override(locale) = value {
                    self.locale = locale;
                }
            }
            UiAppearanceScope::Window(window) => match value {
                Inheritance::Inherit => {
                    self.window_locales.remove(&window.0);
                }
                Inheritance::Override(locale) => {
                    self.window_locales
                        .insert(window.0, Inheritance::Override(locale));
                }
            },
            UiAppearanceScope::Tab(tab) => match value {
                Inheritance::Inherit => {
                    self.tab_locales.remove(&tab.0);
                }
                Inheritance::Override(locale) => {
                    self.tab_locales
                        .insert(tab.0, Inheritance::Override(locale));
                }
            },
        }
    }

    pub(crate) fn set_visibility(
        &mut self,
        action: UiActionId,
        scope: UiAppearanceScope,
        value: Inheritance<UiElementVisibility>,
    ) {
        let key = action.key().to_owned();
        match scope {
            UiAppearanceScope::Global => match value {
                Inheritance::Inherit => {
                    self.surface_visibility.remove(&key);
                }
                Inheritance::Override(visibility) => {
                    self.surface_visibility.insert(key, visibility);
                }
            },
            UiAppearanceScope::Window(window) => {
                let entry = self.window_surface_visibility.entry(window.0).or_default();
                match value {
                    Inheritance::Inherit => {
                        entry.remove(&key);
                        if entry.is_empty() {
                            self.window_surface_visibility.remove(&window.0);
                        }
                    }
                    Inheritance::Override(visibility) => {
                        entry.insert(key, Inheritance::Override(visibility));
                    }
                }
            }
            UiAppearanceScope::Tab(tab) => {
                let entry = self.tab_surface_visibility.entry(tab.0).or_default();
                match value {
                    Inheritance::Inherit => {
                        entry.remove(&key);
                        if entry.is_empty() {
                            self.tab_surface_visibility.remove(&tab.0);
                        }
                    }
                    Inheritance::Override(visibility) => {
                        entry.insert(key, Inheritance::Override(visibility));
                    }
                }
            }
        }
    }

    /// Apply a typed patch arriving from `ct ui ...` via [`cloud_terrastodon_shell::WindowAction::UiPreferences`].
    pub fn apply_patch(&mut self, patch: UiAppearancePatch) -> Result<()> {
        if let Some(theme) = patch.theme {
            self.theme = theme;
        }
        if let Some((window_id, mode)) = patch.window_theme {
            self.set_window_theme(PortalWindowId(window_id), mode);
        }
        if let Some(locale) = patch.locale {
            self.locale = locale;
        }
        if let Some((window_id, locale)) = patch.window_locale {
            self.set_locale(UiAppearanceScope::Window(PortalWindowId(window_id)), locale);
        }
        if let Some((tab_id, locale)) = patch.tab_locale {
            self.set_locale(UiAppearanceScope::Tab(PortalTabId(tab_id)), locale);
        }
        if let Some(palette) = patch.chat_palette {
            self.chat_palette = palette;
        }
        for (key, visibility) in patch.surface_visibility {
            let action: UiActionId = key.parse()?;
            self.set_visibility(
                action,
                UiAppearanceScope::Global,
                Inheritance::Override(visibility),
            );
        }
        for (window_id, key, visibility) in patch.window_surface_visibility {
            let action: UiActionId = key.parse()?;
            self.set_visibility(
                action,
                UiAppearanceScope::Window(PortalWindowId(window_id)),
                visibility,
            );
        }
        for (tab_id, key, visibility) in patch.tab_surface_visibility {
            let action: UiActionId = key.parse()?;
            self.set_visibility(
                action,
                UiAppearanceScope::Tab(PortalTabId(tab_id)),
                visibility,
            );
        }
        Ok(())
    }

    /// Keep legacy `PortalNavigationPreferences` booleans mirrored for backward compatibility
    /// when a user or `ct ui` edits global toolbar or status-bar action visibility.
    pub(crate) fn sync_legacy_navigation(&self, ctx: &Context) {
        let mut nav = PortalNavigationPreferences::load(ctx);
        let original = nav;
        for action in UiActionId::ALL {
            if let Some(&visibility) = self.surface_visibility.get(action.key()) {
                nav.set_legacy_visibility_by_key(action.key(), visibility.is_always_inline());
            }
        }
        if nav != original {
            PortalNavigationPreferences::save(ctx, nav);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_rgb_color::UiRgbColor;

    #[test]
    fn appearance_preferences_cascade_global_window_and_tab_and_roundtrip_json() -> Result<()> {
        let mut prefs = UiAppearancePreferences::default();
        assert_eq!(
            prefs.effective_theme(PortalWindowId::ROOT),
            UiThemeMode::System
        );
        assert_eq!(
            prefs.effective_locale(PortalWindowId::ROOT, Some(PortalTabId(1))),
            Locale::En
        );

        let mut patch = UiAppearancePatch {
            theme: Some(UiThemeMode::Dark),
            window_theme: Some((2, Inheritance::Override(UiThemeMode::Light))),
            locale: Some(Locale::Fr),
            tab_locale: Some((7, Inheritance::Override(Locale::En))),
            chat_palette: Some(UiChatPaletteOverride {
                user: Some(UiRgbColor::new(16, 137, 62)),
                ..Default::default()
            }),
            ..Default::default()
        };
        patch
            .surface_visibility
            .insert("chat.resend".into(), UiElementVisibility::Always);
        patch.window_surface_visibility.push((
            2,
            "chat.resend".into(),
            Inheritance::Override(UiElementVisibility::Hidden),
        ));
        patch.tab_surface_visibility.push((
            7,
            "chat.resend".into(),
            Inheritance::Override(UiElementVisibility::OnHover),
        ));
        prefs.apply_patch(patch)?;

        assert_eq!(
            prefs.effective_theme(PortalWindowId::ROOT),
            UiThemeMode::Dark
        );
        assert_eq!(prefs.effective_theme(PortalWindowId(2)), UiThemeMode::Light);

        assert_eq!(
            prefs.effective_locale(PortalWindowId::ROOT, Some(PortalTabId(1))),
            Locale::Fr
        );
        assert_eq!(
            prefs.effective_locale(PortalWindowId(2), Some(PortalTabId(7))),
            Locale::En
        );

        assert_eq!(
            prefs.effective_visibility(
                UiActionId::ChatResend,
                PortalWindowId::ROOT,
                Some(PortalTabId(1)),
                None
            ),
            UiElementVisibility::Always
        );
        assert_eq!(
            prefs.effective_visibility(
                UiActionId::ChatResend,
                PortalWindowId(2),
                Some(PortalTabId(1)),
                None
            ),
            UiElementVisibility::Hidden
        );
        assert_eq!(
            prefs.effective_visibility(
                UiActionId::ChatResend,
                PortalWindowId(2),
                Some(PortalTabId(7)),
                None
            ),
            UiElementVisibility::OnHover
        );

        let encoded = facet_json::to_string(&prefs)?;
        let decoded: UiAppearancePreferences = facet_json::from_str(&encoded)?;
        assert_eq!(decoded, prefs);
        Ok(())
    }

    #[test]
    fn shell_theme_override_persists_across_locale_edits_and_yields_to_explicit_mode_change()
    -> Result<()> {
        use cloud_terrastodon_ui_shell::shell_theme_id::ShellThemeId;
        use cloud_terrastodon_ui_shell::shell_theme_selection::ShellThemeSelection;
        use cloud_terrastodon_ui_shell::shell_theme_store::ShellThemeStore;
        use tempfile::TempDir;

        let dir = TempDir::new()?;
        let store = ShellThemeStore::load_from(dir.path().to_path_buf());
        let ctx = Context::default();

        // Pin Teamy Slate at the per-app ShellThemeSelection layer.
        ShellAppearancePreferences::mutate(&ctx, |shell| {
            shell.set_app_theme_selection(Inheritance::Override(ShellThemeSelection::pinned(
                ShellThemeId::teamy_slate(),
            )));
        });
        assert_eq!(
            store
                .resolve_theme(
                    &ShellAppearancePreferences::load(&ctx),
                    PortalWindowId::ROOT,
                    false
                )
                .id,
            ShellThemeId::teamy_slate()
        );

        // Editing locale or chat palette through UiAppearancePreferences keeps Teamy Slate active.
        UiAppearancePreferences::mutate(&ctx, |prefs| {
            prefs.locale = Locale::Fr;
        });
        assert_eq!(
            store
                .resolve_theme(
                    &ShellAppearancePreferences::load(&ctx),
                    PortalWindowId::ROOT,
                    false
                )
                .id,
            ShellThemeId::teamy_slate()
        );

        // Explicitly changing legacy UiThemeMode (e.g. via `ct ui` patch) clears the old app_theme pin.
        UiAppearancePreferences::mutate(&ctx, |prefs| {
            prefs.theme = UiThemeMode::Light;
        });
        assert_eq!(
            store
                .resolve_theme(
                    &ShellAppearancePreferences::load(&ctx),
                    PortalWindowId::ROOT,
                    true
                )
                .id,
            ShellThemeId::azure_light()
        );
        Ok(())
    }
}
