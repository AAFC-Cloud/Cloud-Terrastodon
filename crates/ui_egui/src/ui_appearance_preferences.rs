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
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

/// Persisted declarative UI appearance preferences cascading across
/// `Global -> Window -> Split/Tab`.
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
    pub(crate) fn id() -> Id {
        Id::new("ui-appearance-preferences-v1")
    }

    pub(crate) fn load(ctx: &Context) -> Self {
        ctx.data_mut(|data| {
            let id = Self::id();
            if let Some(current) = data.get_temp::<Self>(id) {
                return current;
            }
            let prefs = data
                .get_persisted::<String>(id)
                .and_then(|text| match facet_json::from_str::<Self>(&text) {
                    Ok(prefs) => Some(prefs),
                    Err(error) => {
                        tracing::warn!(%error, "Cannot restore UI appearance preferences");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(id, prefs.clone());
            prefs
        })
    }

    pub(crate) fn save(ctx: &Context, prefs: &Self) {
        ctx.data_mut(|data| {
            let id = Self::id();
            data.insert_temp(id, prefs.clone());
            match facet_json::to_string(prefs) {
                Ok(text) => data.insert_persisted(id, text),
                Err(error) => tracing::warn!(%error, "Cannot save UI appearance preferences"),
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
    pub(crate) fn effective_theme(&self, window: PortalWindowId) -> UiThemeMode {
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
                    .and_then(|nav| nav.legacy_visibility_for(action))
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
                nav.set_legacy_visibility(action, visibility.is_always_inline());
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
            UiThemeMode::Light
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
}
