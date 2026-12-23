use facet::Facet;

/// Set the global or per-window UI theme mode (`light`, `dark`, `system`, or `--inherit` with `--window-id`).
#[derive(Debug, Default, Facet)]
pub struct UiThemeSetArgs {
    /// Theme mode: `light`, `dark`, or `system`. Omit when passing `--inherit`.
    #[facet(figue::positional, default)]
    pub theme: Option<String>,
    /// Apply the change as an override on a specific window ID instead of globally.
    #[facet(figue::named, default)]
    pub window_id: Option<u64>,
    /// Clear a window override so it inherits the global theme. Requires `--window-id`.
    #[facet(figue::named, default)]
    pub inherit: bool,
    /// Process ID of the target window. Defaults to the sole reachable window.
    #[facet(figue::named, default)]
    pub pid: Option<u32>,
}

cloud_terrastodon_registry::register_thing!(UiThemeSetArgs);
cloud_terrastodon_registry::register_agent_command!(UiThemeSetArgs, effects = [Write]);
