use crate::locale::Locale;
use crate::portal_page::PortalPage;
use cloud_terrastodon_ui_shell::shell_strings::ShellStrings;

/// Compile-time checked UI copy catalog for English and French.
///
/// Every key is a concrete Rust field so missing translations fail compilation,
/// and pluralized phrases use explicit typed helper methods.
#[derive(Clone, Copy, Debug)]
pub struct UiStrings {
    pub locale: Locale,
    // Toolbar & chrome
    pub browser_toolbar: &'static str,
    pub back: &'static str,
    pub forward: &'static str,
    pub refresh: &'static str,
    pub home: &'static str,
    pub studio: &'static str,
    pub address_bar: &'static str,
    pub address_format: &'static str,
    pub open_in_browser: &'static str,
    pub favorite: &'static str,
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
    // Theme & appearance
    pub theme: &'static str,
    pub chat_theme: &'static str,
    pub change_theme: &'static str,
    pub customize_chat_theme: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub theme_system: &'static str,
    pub language: &'static str,
    pub appearance_intro: &'static str,
    pub chat_theme_intro: &'static str,
    pub customize_bubble_color: &'static str,
    pub reset_to_windows_accent: &'static str,
    pub custom_bubble_colors: &'static str,
    pub live_preview: &'static str,
    pub user_bubble: &'static str,
    pub agent_bubble: &'static str,
    pub tool_bubble: &'static str,
    pub system_bubble: &'static str,
    pub error_bubble: &'static str,
    pub chrome_surfaces: &'static str,
    pub chat_bubble_actions: &'static str,
    pub surface_browser_toolbar: &'static str,
    pub surface_status_bar: &'static str,
    pub surface_chat_bubble: &'static str,
    // Agent Chat message bubble actions
    pub copy: &'static str,
    pub copy_with_command: &'static str,
    pub copy_with_error: &'static str,
    pub copy_paired: &'static str,
    pub plain_text: &'static str,
    pub markdown: &'static str,
    pub formatted: &'static str,
    pub sent_to_model: &'static str,
    pub full_view: &'static str,
    pub resend: &'static str,
    pub edit_and_resend: &'static str,
    pub token_badge: &'static str,
    pub local_only: &'static str,
    pub message_actions: &'static str,
    pub customize_actions: &'static str,
    pub you_sender: &'static str,
    pub assistant_sender: &'static str,
    pub tool_sender: &'static str,
    pub tool_command_sender: &'static str,
    pub error_sender: &'static str,
    pub stopped_sender: &'static str,
    pub system_prompt_heading: &'static str,
}

const EN_STRINGS: UiStrings = UiStrings {
    locale: Locale::En,
    browser_toolbar: "Browser toolbar",
    back: "Back",
    forward: "Forward",
    refresh: "Refresh",
    home: "Home",
    studio: "Studio",
    address_bar: "Address bar",
    address_format: "Address format",
    open_in_browser: "Open in browser",
    favorite: "Favorite",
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
    chat_theme: "Chat theme",
    change_theme: "Change theme",
    customize_chat_theme: "Customize chat theme",
    theme_light: "Light",
    theme_dark: "Dark",
    theme_system: "System",
    language: "Language",
    appearance_intro: "Configure light or dark mode, display language, and chrome action visibility across Global, Window, and Tab scopes.",
    chat_theme_intro: "Customize Agent Chat bubble colors and message action visibility. Leaving a bubble color unset derives it from your Windows accent.",
    customize_bubble_color: "Customize bubble color",
    reset_to_windows_accent: "Reset all to Windows accent",
    custom_bubble_colors: "Bubble colors",
    live_preview: "Live preview",
    user_bubble: "You",
    agent_bubble: "Assistant",
    tool_bubble: "Tool",
    system_bubble: "System",
    error_bubble: "Error",
    chrome_surfaces: "Chrome action surfaces",
    chat_bubble_actions: "Chat message bubble actions",
    surface_browser_toolbar: "Browser toolbar",
    surface_status_bar: "Status bar",
    surface_chat_bubble: "Chat message bubble",
    copy: "Copy",
    copy_with_command: "Copy with command",
    copy_with_error: "Copy with error",
    copy_paired: "Copy with command/error",
    plain_text: "Plain text",
    markdown: "Markdown",
    formatted: "Formatted",
    sent_to_model: "Sent to model",
    full_view: "Full view",
    resend: "Resend",
    edit_and_resend: "Edit & Resend",
    token_badge: "Token estimate badge",
    local_only: "· Local only",
    message_actions: "Message actions",
    customize_actions: "Customize actions",
    you_sender: "You",
    assistant_sender: "Assistant",
    tool_sender: "Tool",
    tool_command_sender: "Tool command",
    error_sender: "Error",
    stopped_sender: "Stopped",
    system_prompt_heading: "System prompt",
};

const FR_STRINGS: UiStrings = UiStrings {
    locale: Locale::Fr,
    browser_toolbar: "Barre de navigation",
    back: "Précédent",
    forward: "Suivant",
    refresh: "Actualiser",
    home: "Accueil",
    studio: "Studio",
    address_bar: "Barre d'adresse",
    address_format: "Format d'adresse",
    open_in_browser: "Ouvrir dans le navigateur",
    favorite: "Favori",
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
    chat_theme: "Thème du clavardage",
    change_theme: "Changer le thème",
    customize_chat_theme: "Personnaliser le thème du clavardage",
    theme_light: "Clair",
    theme_dark: "Sombre",
    theme_system: "Système",
    language: "Langue",
    appearance_intro: "Configurez le mode clair ou sombre, la langue d'affichage et la visibilité des actions aux niveaux Global, Fenêtre et Onglet.",
    chat_theme_intro: "Personnalisez les couleurs des bulles du clavardage et la visibilité des actions de message. Sans couleur personnalisée, la couleur d'accentuation Windows est utilisée.",
    customize_bubble_color: "Personnaliser la couleur de la bulle",
    reset_to_windows_accent: "Tout réinitialiser à l'accent Windows",
    custom_bubble_colors: "Couleurs des bulles",
    live_preview: "Aperçu en direct",
    user_bubble: "Vous",
    agent_bubble: "Assistant",
    tool_bubble: "Outil",
    system_bubble: "Système",
    error_bubble: "Erreur",
    chrome_surfaces: "Surfaces d'action de l'interface",
    chat_bubble_actions: "Actions des bulles de message",
    surface_browser_toolbar: "Barre de navigation",
    surface_status_bar: "Barre d'état",
    surface_chat_bubble: "Bulle de message",
    copy: "Copier",
    copy_with_command: "Copier avec la commande",
    copy_with_error: "Copier avec l'erreur",
    copy_paired: "Copier avec commande/erreur",
    plain_text: "Texte brut",
    markdown: "Markdown",
    formatted: "Formaté",
    sent_to_model: "Envoyé au modèle",
    full_view: "Vue complète",
    resend: "Renvoyer",
    edit_and_resend: "Modifier et renvoyer",
    token_badge: "Badge d'estimation de jetons",
    local_only: "· Local seulement",
    message_actions: "Actions du message",
    customize_actions: "Personnaliser les actions",
    you_sender: "Vous",
    assistant_sender: "Assistant",
    tool_sender: "Outil",
    tool_command_sender: "Commande d'outil",
    error_sender: "Erreur",
    stopped_sender: "Arrêté",
    system_prompt_heading: "Invite système",
};

impl UiStrings {
    /// Return the compile-time string catalog for `locale`.
    #[must_use]
    pub const fn for_locale(locale: Locale) -> &'static Self {
        match locale {
            Locale::En => &EN_STRINGS,
            Locale::Fr => &FR_STRINGS,
        }
    }

    /// Localized title for portal pages that carry explicit En/Fr translations,
    /// falling back to [`PortalPage::title`] for service-specific nouns.
    #[must_use]
    pub fn page_title(&self, page: PortalPage) -> &'static str {
        match (self.locale, page) {
            (Locale::Fr, PortalPage::Favorites) => "Favoris",
            (Locale::Fr, PortalPage::Home) => "Accueil",
            (Locale::Fr, PortalPage::About) => "À propos",
            (Locale::Fr, PortalPage::Theme) => "Thème",
            (Locale::Fr, PortalPage::ChatTheme) => "Thème du clavardage",
            (Locale::Fr, PortalPage::Logs) => "Journaux",
            (Locale::Fr, PortalPage::BackgroundWork) => "Tâches en arrière-plan",
            (Locale::Fr, PortalPage::History) => "Historique",
            (Locale::Fr, PortalPage::AgentChat) => "Clavardages",
            (Locale::Fr, PortalPage::Notebooks) => "Carnets",
            (Locale::Fr, PortalPage::AgentChatModels) => "Modèles",
            (Locale::Fr, PortalPage::AgentChatTools) => "Règles et profils",
            (Locale::Fr, PortalPage::AgentChatPrompt) => "Invite système",
            (Locale::Fr, PortalPage::ShellCommands) => "Commandes",
            (Locale::Fr, PortalPage::DemoMode) => "Mode démo",
            _ => page.title(),
        }
    }

    /// Explicit plural helper for queued chat messages.
    #[must_use]
    pub fn queued_messages(&self, count: usize) -> String {
        match (self.locale, count) {
            (Locale::En, 1) => "1 queued message".to_owned(),
            (Locale::En, n) => format!("{n} queued messages"),
            (Locale::Fr, 0 | 1) => format!("{count} message en attente"),
            (Locale::Fr, n) => format!("{n} messages en attente"),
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

    /// Explicit plural helper for approximate token estimates on chat bubbles.
    #[must_use]
    pub fn text_tokens_estimate(&self, formatted: &str, count: u64) -> String {
        match (self.locale, count) {
            (Locale::En, 1) => format!("≈{formatted} text token"),
            (Locale::En, _) => format!("≈{formatted} text tokens"),
            (Locale::Fr, 0 | 1) => format!("≈{formatted} jeton texte"),
            (Locale::Fr, _) => format!("≈{formatted} jetons texte"),
        }
    }
}

impl AsRef<ShellStrings> for UiStrings {
    fn as_ref(&self) -> &ShellStrings {
        ShellStrings::for_locale(self.locale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_and_fr_catalogs_are_populated_and_distinct_for_localized_labels() {
        let en = UiStrings::for_locale(Locale::En);
        let fr = UiStrings::for_locale(Locale::Fr);
        assert_eq!(en.locale, Locale::En);
        assert_eq!(fr.locale, Locale::Fr);
        assert_ne!(en.theme, fr.theme);
        assert_ne!(en.resend, fr.resend);
        assert_ne!(en.edit_and_resend, fr.edit_and_resend);
        assert_ne!(en.browser_toolbar, fr.browser_toolbar);
        assert_eq!(en.page_title(PortalPage::Theme), "Theme");
        assert_eq!(fr.page_title(PortalPage::Theme), "Thème");
        assert_eq!(en.page_title(PortalPage::ChatTheme), "Chat theme");
        assert_eq!(fr.page_title(PortalPage::ChatTheme), "Thème du clavardage");
    }

    #[test]
    fn plural_helpers_handle_singular_zero_and_plural_in_both_locales() {
        let en = UiStrings::for_locale(Locale::En);
        let fr = UiStrings::for_locale(Locale::Fr);

        assert_eq!(en.queued_messages(0), "0 queued messages");
        assert_eq!(en.queued_messages(1), "1 queued message");
        assert_eq!(en.queued_messages(3), "3 queued messages");
        assert_eq!(fr.queued_messages(0), "0 message en attente");
        assert_eq!(fr.queued_messages(1), "1 message en attente");
        assert_eq!(fr.queued_messages(3), "3 messages en attente");

        assert_eq!(en.selected_tabs(1), "1 selected tab");
        assert_eq!(en.selected_tabs(2), "2 selected tabs");
        assert_eq!(fr.selected_tabs(1), "1 onglet sélectionné");
        assert_eq!(fr.selected_tabs(2), "2 onglets sélectionnés");

        assert_eq!(en.text_tokens_estimate("1", 1), "≈1 text token");
        assert_eq!(en.text_tokens_estimate("42", 42), "≈42 text tokens");
        assert_eq!(fr.text_tokens_estimate("1", 1), "≈1 jeton texte");
        assert_eq!(fr.text_tokens_estimate("42", 42), "≈42 jetons texte");
    }
}
