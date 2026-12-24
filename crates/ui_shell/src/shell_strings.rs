use crate::locale::Locale;

/// Compile-time checked shell chrome copy catalog for English and French.
///
/// Hosts that add domain-specific translations can embed or compose `ShellStrings`
/// via `AsRef<ShellStrings>`.
#[derive(Clone, Copy, Debug)]
pub struct ShellStrings {
    pub locale: Locale,
    // Toolbar & chrome
    pub browser_toolbar: &'static str,
    pub back: &'static str,
    pub forward: &'static str,
    pub refresh: &'static str,
    pub home: &'static str,
    pub address_bar: &'static str,
    pub history: &'static str,
    pub status_bar: &'static str,
    pub background_work: &'static str,
    pub log_notices: &'static str,
    pub split_settings: &'static str,
    pub browser_toolbar_per_split: &'static str,
    pub main_navigation_per_split: &'static str,
    pub status_bar_per_split: &'static str,
    pub new_split_panes: &'static str,
    pub browser_tabs: &'static str,
    pub main_navigation: &'static str,
    pub resource_navigation: &'static str,
    pub folded_collapsed_hint: &'static str,
    // Visibility & scope
    pub visibility: &'static str,
    pub visibility_always: &'static str,
    pub visibility_on_hover: &'static str,
    pub visibility_menu_only: &'static str,
    pub visibility_hidden: &'static str,
    pub inherit_parent: &'static str,
    pub scope_global: &'static str,
    pub scope_window: &'static str,
    pub scope_tab: &'static str,
    pub reset: &'static str,
    // Theme & language
    pub theme: &'static str,
    pub change_theme: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub theme_system: &'static str,
    pub language: &'static str,
}

const EN_SHELL_STRINGS: ShellStrings = ShellStrings {
    locale: Locale::En,
    browser_toolbar: "Browser toolbar",
    back: "Back",
    forward: "Forward",
    refresh: "Refresh",
    home: "Home",
    address_bar: "Address bar",
    history: "History",
    status_bar: "Status bar",
    background_work: "Background work",
    log_notices: "Log notices",
    split_settings: "Split settings",
    browser_toolbar_per_split: "Browser toolbar per split",
    main_navigation_per_split: "Main navigation per split",
    status_bar_per_split: "Status bar per split",
    new_split_panes: "New split panes",
    browser_tabs: "Browser tabs",
    main_navigation: "Main navigation",
    resource_navigation: "Resource navigation",
    folded_collapsed_hint: "Folded shows icons. Collapsed hides the strip.",
    visibility: "Visibility",
    visibility_always: "Always",
    visibility_on_hover: "On hover",
    visibility_menu_only: "Menu only",
    visibility_hidden: "Hidden",
    inherit_parent: "Inherit",
    scope_global: "Global",
    scope_window: "This window",
    scope_tab: "This tab",
    reset: "Reset",
    theme: "Theme",
    change_theme: "Change theme",
    theme_light: "Light",
    theme_dark: "Dark",
    theme_system: "System",
    language: "Language",
};

const FR_SHELL_STRINGS: ShellStrings = ShellStrings {
    locale: Locale::Fr,
    browser_toolbar: "Barre de navigation",
    back: "Précédent",
    forward: "Suivant",
    refresh: "Actualiser",
    home: "Accueil",
    address_bar: "Barre d'adresse",
    history: "Historique",
    status_bar: "Barre d'état",
    background_work: "Tâches en arrière-plan",
    log_notices: "Avis de journal",
    split_settings: "Paramètres de division",
    browser_toolbar_per_split: "Barre de navigation par volet",
    main_navigation_per_split: "Navigation principale par volet",
    status_bar_per_split: "Barre d'état par volet",
    new_split_panes: "Nouveaux volets divisés",
    browser_tabs: "Onglets du navigateur",
    main_navigation: "Navigation principale",
    resource_navigation: "Navigation des ressources",
    folded_collapsed_hint: "Replié affiche les icônes. Réduit masque la bande.",
    visibility: "Visibilité",
    visibility_always: "Toujours",
    visibility_on_hover: "Au survol",
    visibility_menu_only: "Menu seulement",
    visibility_hidden: "Masqué",
    inherit_parent: "Hériter",
    scope_global: "Global",
    scope_window: "Cette fenêtre",
    scope_tab: "Cet onglet",
    reset: "Réinitialiser",
    theme: "Thème",
    change_theme: "Changer le thème",
    theme_light: "Clair",
    theme_dark: "Sombre",
    theme_system: "Système",
    language: "Langue",
};

impl ShellStrings {
    /// Return the compile-time shell string catalog for `locale`.
    #[must_use]
    pub const fn for_locale(locale: Locale) -> &'static Self {
        match locale {
            Locale::En => &EN_SHELL_STRINGS,
            Locale::Fr => &FR_SHELL_STRINGS,
        }
    }

    /// Explicit plural helper for selected tabs.
    #[must_use]
    pub fn selected_tabs(&self, count: usize) -> String {
        match (self.locale, count) {
            (Locale::En, 1) => "1 selected tab".to_owned(),
            (Locale::En, n) => format!("{n} selected tabs"),
            (Locale::Fr, 0 | 1) => format!("{count} onglet sélectionné"),
            (Locale::Fr, n) => format!("{n} onglets sélectionnés"),
        }
    }
}

impl AsRef<ShellStrings> for ShellStrings {
    fn as_ref(&self) -> &ShellStrings {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_and_fr_shell_catalogs_cover_plural_selected_tabs() {
        let en = ShellStrings::for_locale(Locale::En);
        let fr = ShellStrings::for_locale(Locale::Fr);
        assert_ne!(en.theme, fr.theme);
        assert_ne!(en.browser_toolbar, fr.browser_toolbar);
        assert_eq!(en.selected_tabs(1), "1 selected tab");
        assert_eq!(en.selected_tabs(2), "2 selected tabs");
        assert_eq!(fr.selected_tabs(1), "1 onglet sélectionné");
        assert_eq!(fr.selected_tabs(2), "2 onglets sélectionnés");
    }
}
