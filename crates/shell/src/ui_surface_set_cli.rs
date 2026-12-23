use facet::Facet;

/// Set visibility for an action on a declarative UI action surface (`always`, `on-hover`, `menu-only`, `hidden`, or `--inherit`).
#[derive(Debug, Default, Facet)]
pub struct UiSurfaceSetArgs {
    /// Action key (for example `toolbar.home`, `status-bar.work`, `chat.resend`, `chat.token-badge`).
    #[facet(figue::positional)]
    pub action: String,
    /// Visibility mode: `always`, `on-hover`, `menu-only`, or `hidden`. Omit when passing `--inherit`.
    #[facet(figue::positional, default)]
    pub visibility: Option<String>,
    /// Override visibility for one window ID.
    #[facet(figue::named, default)]
    pub window_id: Option<u64>,
    /// Override visibility for one tab ID.
    #[facet(figue::named, default)]
    pub tab_id: Option<u64>,
    /// Clear a window or tab override so it inherits from its parent scope.
    #[facet(figue::named, default)]
    pub inherit: bool,
    /// Process ID of the target window. Defaults to the sole reachable window.
    #[facet(figue::named, default)]
    pub pid: Option<u32>,
}

cloud_terrastodon_registry::register_thing!(UiSurfaceSetArgs);
cloud_terrastodon_registry::register_agent_command!(UiSurfaceSetArgs, effects = [Write]);
