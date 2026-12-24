use crate::inheritance::Inheritance;
use crate::locale::Locale;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use crate::shell_strings::ShellStrings;
use crate::shell_theme_choice::ShellThemeChoice;
use crate::shell_theme_id::ShellThemeId;
use crate::shell_theme_selection::ShellThemeSelection;
use crate::shell_theme_store::ShellThemeStore;
use crate::ui_appearance_scope::UiAppearanceScope;
use crate::ui_element_visibility::UiElementVisibility;
use crate::ui_theme_mode::UiThemeMode;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Ui;
use facet::Facet;
use std::collections::BTreeMap;

/// Persisted declarative shell appearance preferences cascading across
/// `Global -> Window -> Split/Tab`.
///
/// Shares the `ui-appearance-preferences-v1` persisted memory key so desktop
/// hosts keep theme, locale, and action visibility synchronized with the shell
/// chrome without coupling the shell to host-specific palettes.
#[derive(Clone, Debug, Default, Eq, PartialEq, Facet)]
pub struct ShellAppearancePreferences {
    #[facet(default)]
    pub theme: UiThemeMode,
    #[facet(default)]
    pub window_themes: BTreeMap<u64, Inheritance<UiThemeMode>>,
    #[facet(default = Inheritance::<ShellThemeSelection>::Inherit)]
    pub app_theme: Inheritance<ShellThemeSelection>,
    #[facet(default)]
    pub window_theme_selections: BTreeMap<u64, Inheritance<ShellThemeSelection>>,
    #[facet(default)]
    pub locale: Locale,
    #[facet(default)]
    pub window_locales: BTreeMap<u64, Inheritance<Locale>>,
    #[facet(default)]
    pub tab_locales: BTreeMap<u64, Inheritance<Locale>>,
    #[facet(default)]
    pub surface_visibility: BTreeMap<String, UiElementVisibility>,
    #[facet(default)]
    pub window_surface_visibility:
        BTreeMap<u64, BTreeMap<String, Inheritance<UiElementVisibility>>>,
    #[facet(default)]
    pub tab_surface_visibility: BTreeMap<u64, BTreeMap<String, Inheritance<UiElementVisibility>>>,
}

impl ShellAppearancePreferences {
    #[must_use]
    pub fn id() -> Id {
        Id::new("ui-appearance-preferences-v1")
    }

    #[must_use]
    pub fn load(ctx: &Context) -> Self {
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
                        tracing::warn!(%error, "Cannot restore shell appearance preferences");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(id, prefs.clone());
            prefs
        })
    }

    pub fn save(ctx: &Context, prefs: &Self) {
        ctx.data_mut(|data| {
            let id = Self::id();
            data.insert_temp(id, prefs.clone());
            match facet_json::to_string(prefs) {
                Ok(text) => data.insert_persisted(id, text),
                Err(error) => tracing::warn!(%error, "Cannot save shell appearance preferences"),
            }
        });
        ctx.request_repaint();
    }

    pub fn edit(ui: &mut Ui, controls: impl FnOnce(&mut Self, &mut Ui)) {
        let previous = Self::load(ui.ctx());
        let mut prefs = previous.clone();
        controls(&mut prefs, ui);
        if prefs != previous {
            Self::save(ui.ctx(), &prefs);
        }
    }

    pub fn mutate(ctx: &Context, update: impl FnOnce(&mut Self)) {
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

    /// Resolve the per-app theme selection override, translating legacy `Light`/`Dark`
    /// values when no explicit `app_theme` preset override has been stored.
    #[must_use]
    pub fn effective_app_theme_override(&self) -> Inheritance<ShellThemeSelection> {
        match &self.app_theme {
            Inheritance::Override(selection) => Inheritance::Override(selection.clone()),
            Inheritance::Inherit => match self.theme {
                UiThemeMode::System => Inheritance::Inherit,
                UiThemeMode::Light => {
                    Inheritance::Override(ShellThemeSelection::pinned(ShellThemeId::azure_light()))
                }
                UiThemeMode::Dark => {
                    Inheritance::Override(ShellThemeSelection::pinned(ShellThemeId::azure_dark()))
                }
            },
        }
    }

    /// Resolve a per-window theme selection override, translating legacy window overrides
    /// when no explicit `window_theme_selections` entry has been stored.
    #[must_use]
    pub fn effective_window_theme_override(
        &self,
        window: PortalWindowId,
    ) -> Inheritance<ShellThemeSelection> {
        if let Some(selection) = self.window_theme_selections.get(&window.0) {
            return selection.clone();
        }
        match self
            .window_themes
            .get(&window.0)
            .copied()
            .unwrap_or_default()
        {
            Inheritance::Inherit => Inheritance::Inherit,
            Inheritance::Override(UiThemeMode::System) => {
                Inheritance::Override(ShellThemeSelection::default())
            }
            Inheritance::Override(UiThemeMode::Light) => {
                Inheritance::Override(ShellThemeSelection::pinned(ShellThemeId::azure_light()))
            }
            Inheritance::Override(UiThemeMode::Dark) => {
                Inheritance::Override(ShellThemeSelection::pinned(ShellThemeId::azure_dark()))
            }
        }
    }

    pub fn set_app_theme_selection(&mut self, value: Inheritance<ShellThemeSelection>) {
        self.app_theme = value;
        self.theme = UiThemeMode::System;
    }

    pub fn set_window_theme_selection(
        &mut self,
        window: PortalWindowId,
        value: Inheritance<ShellThemeSelection>,
    ) {
        self.window_themes.remove(&window.0);
        match value {
            Inheritance::Inherit => {
                self.window_theme_selections.remove(&window.0);
            }
            Inheritance::Override(selection) => {
                self.window_theme_selections
                    .insert(window.0, Inheritance::Override(selection));
            }
        }
    }

    /// Resolve effective locale for `(window, tab)`, cascading `Global -> Window -> Tab`.
    #[must_use]
    pub fn effective_locale(&self, window: PortalWindowId, tab: Option<PortalTabId>) -> Locale {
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

    /// Convenience accessor for compiled shell chrome strings at `(window, tab)`.
    #[must_use]
    pub fn strings(
        &self,
        window: PortalWindowId,
        tab: Option<PortalTabId>,
    ) -> &'static ShellStrings {
        ShellStrings::for_locale(self.effective_locale(window, tab))
    }

    /// Resolve effective action visibility by string key across `Global -> Window -> Tab`,
    /// falling back to legacy navigation booleans and then `default_visibility`.
    #[must_use]
    pub fn effective_visibility_by_key(
        &self,
        key: &str,
        default_visibility: UiElementVisibility,
        window: PortalWindowId,
        tab: Option<PortalTabId>,
        legacy_navigation: Option<&PortalNavigationPreferences>,
    ) -> UiElementVisibility {
        let global = self
            .surface_visibility
            .get(key)
            .copied()
            .unwrap_or_else(|| {
                legacy_navigation
                    .and_then(|nav| nav.legacy_visibility_by_key(key))
                    .unwrap_or(default_visibility)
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

    pub fn set_window_theme(&mut self, window: PortalWindowId, value: Inheritance<UiThemeMode>) {
        self.window_theme_selections.remove(&window.0);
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

    pub fn set_locale(&mut self, scope: UiAppearanceScope, value: Inheritance<Locale>) {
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

    pub fn set_visibility_by_key(
        &mut self,
        key: &str,
        scope: UiAppearanceScope,
        value: Inheritance<UiElementVisibility>,
    ) {
        let key = key.to_owned();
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

    /// Standard inline Theme + Language context menu controls reusable by any
    /// shell consumer without needing a dedicated Theme settings page.
    pub fn show_theme_and_language_menu(
        ui: &mut Ui,
        window_id: PortalWindowId,
        tab_id: Option<PortalTabId>,
    ) {
        let strings = Self::load(ui.ctx()).strings(window_id, tab_id);
        ui.menu_button(strings.theme, |ui| {
            let mut store = ShellThemeStore::cached(ui.ctx());
            let themes: Vec<(ShellThemeId, String)> = store
                .all_themes()
                .into_iter()
                .map(|t| (t.id.clone(), t.name.clone()))
                .collect();

            ui.weak("Shared global");
            let global_is_auto = matches!(store.global_selection.choice, ShellThemeChoice::Auto);
            if ui
                .selectable_label(global_is_auto, "Auto (System)")
                .clicked()
            {
                let mut next = store.global_selection.clone();
                next.choice = ShellThemeChoice::Auto;
                if store.save_global_selection(next).is_ok() {
                    ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                }
                ui.close();
            }
            for (id, name) in &themes {
                let active = store.global_selection.choice == ShellThemeChoice::Preset(id.clone());
                if ui.selectable_label(active, name).clicked() {
                    let mut next = store.global_selection.clone();
                    next.choice = ShellThemeChoice::Preset(id.clone());
                    if store.save_global_selection(next).is_ok() {
                        ShellThemeStore::store_in_cache(ui.ctx(), store.clone());
                    }
                    ui.close();
                }
            }

            ui.separator();
            Self::edit(ui, |prefs, ui| {
                ui.weak("This app");
                let app_current = prefs.effective_app_theme_override();
                if ui
                    .selectable_label(
                        matches!(app_current, Inheritance::Inherit),
                        format!("Inherit ({})", store.global_selection.summary()),
                    )
                    .clicked()
                {
                    prefs.set_app_theme_selection(Inheritance::Inherit);
                    ui.close();
                }
                for (id, name) in &themes {
                    let chosen = matches!(
                        &app_current,
                        Inheritance::Override(sel)
                            if sel.choice == ShellThemeChoice::Preset(id.clone())
                    );
                    if ui.selectable_label(chosen, name).clicked() {
                        prefs.set_app_theme_selection(Inheritance::Override(
                            ShellThemeSelection::pinned(id.clone()),
                        ));
                        ui.close();
                    }
                }

                ui.separator();
                ui.weak(strings.scope_window);
                let win_current = prefs.effective_window_theme_override(window_id);
                if ui
                    .selectable_label(
                        matches!(win_current, Inheritance::Inherit),
                        strings.inherit_parent,
                    )
                    .clicked()
                {
                    prefs.set_window_theme_selection(window_id, Inheritance::Inherit);
                    ui.close();
                }
                for (id, name) in &themes {
                    let chosen = matches!(
                        &win_current,
                        Inheritance::Override(sel)
                            if sel.choice == ShellThemeChoice::Preset(id.clone())
                    );
                    if ui.selectable_label(chosen, name).clicked() {
                        prefs.set_window_theme_selection(
                            window_id,
                            Inheritance::Override(ShellThemeSelection::pinned(id.clone())),
                        );
                        ui.close();
                    }
                }
            });
        });

        ui.menu_button(strings.language, |ui| {
            Self::edit(ui, |prefs, ui| {
                let strings = prefs.strings(window_id, tab_id);
                ui.weak(strings.scope_global);
                for locale in Locale::ALL {
                    if ui
                        .selectable_label(prefs.locale == locale, locale.native_name())
                        .clicked()
                    {
                        prefs.locale = locale;
                        ui.close();
                    }
                }
                ui.separator();
                ui.weak(strings.scope_window);
                let win_current = prefs
                    .window_locales
                    .get(&window_id.0)
                    .copied()
                    .unwrap_or(Inheritance::Inherit);
                if ui
                    .selectable_label(
                        matches!(win_current, Inheritance::Inherit),
                        format!(
                            "{} ({})",
                            strings.inherit_parent,
                            prefs.locale.native_name()
                        ),
                    )
                    .clicked()
                {
                    prefs.set_locale(UiAppearanceScope::Window(window_id), Inheritance::Inherit);
                    ui.close();
                }
                for locale in Locale::ALL {
                    if ui
                        .selectable_label(
                            win_current == Inheritance::Override(locale),
                            locale.native_name(),
                        )
                        .clicked()
                    {
                        prefs.set_locale(
                            UiAppearanceScope::Window(window_id),
                            Inheritance::Override(locale),
                        );
                        ui.close();
                    }
                }
                if let Some(tab) = tab_id {
                    ui.separator();
                    ui.weak(strings.scope_tab);
                    let tab_current = prefs
                        .tab_locales
                        .get(&tab.0)
                        .copied()
                        .unwrap_or(Inheritance::Inherit);
                    let parent = prefs.effective_locale(window_id, None);
                    if ui
                        .selectable_label(
                            matches!(tab_current, Inheritance::Inherit),
                            format!("{} ({})", strings.inherit_parent, parent.native_name()),
                        )
                        .clicked()
                    {
                        prefs.set_locale(UiAppearanceScope::Tab(tab), Inheritance::Inherit);
                        ui.close();
                    }
                    for locale in Locale::ALL {
                        if ui
                            .selectable_label(
                                tab_current == Inheritance::Override(locale),
                                locale.native_name(),
                            )
                            .clicked()
                        {
                            prefs.set_locale(
                                UiAppearanceScope::Tab(tab),
                                Inheritance::Override(locale),
                            );
                            ui.close();
                        }
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascades_theme_locale_and_surface_visibility_and_ignores_extra_host_fields()
    -> eyre::Result<()> {
        let legacy_ct_json = r#"{
            "theme": "Dark",
            "window_themes": {"2": {"Override": "Light"}},
            "locale": "Fr",
            "tab_locales": {"7": {"Override": "En"}},
            "chat_palette": {"user": {"r": 16, "g": 137, "b": 62}},
            "surface_visibility": {"toolbar.home": "Always"}
        }"#;
        let prefs: ShellAppearancePreferences = facet_json::from_str(legacy_ct_json)?;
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
            prefs.effective_visibility_by_key(
                "toolbar.home",
                UiElementVisibility::Hidden,
                PortalWindowId::ROOT,
                None,
                None
            ),
            UiElementVisibility::Always
        );
        Ok(())
    }
}
