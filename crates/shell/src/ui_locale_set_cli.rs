use facet::Facet;

/// Set the UI display locale (`en` or `fr`) globally, per window, or per tab.
#[derive(Debug, Default, Facet)]
pub struct UiLocaleSetArgs {
    /// Locale code: `en` or `fr`. Omit when passing `--inherit`.
    #[facet(figue::positional, default)]
    pub locale: Option<String>,
    /// Override the locale for one window ID.
    #[facet(figue::named, default)]
    pub window_id: Option<u64>,
    /// Override the locale for one tab ID.
    #[facet(figue::named, default)]
    pub tab_id: Option<u64>,
    /// Clear a window or tab override so it inherits from its parent scope.
    #[facet(figue::named, default)]
    pub inherit: bool,
    /// Process ID of the target window. Defaults to the sole reachable window.
    #[facet(figue::named, default)]
    pub pid: Option<u32>,
}

cloud_terrastodon_registry::register_thing!(UiLocaleSetArgs);
cloud_terrastodon_registry::register_agent_command!(UiLocaleSetArgs, effects = [Write]);
