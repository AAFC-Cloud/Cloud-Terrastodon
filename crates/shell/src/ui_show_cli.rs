use facet::Facet;

/// Show the active Cloud Terrastodon window's declarative UI appearance preferences.
#[derive(Debug, Default, Facet)]
pub struct UiShowArgs {
    /// Process ID of the target window. Defaults to the sole reachable window.
    #[facet(figue::named, default)]
    pub pid: Option<u32>,
}

cloud_terrastodon_registry::register_thing!(UiShowArgs);
cloud_terrastodon_registry::register_agent_command!(UiShowArgs, effects = [Read]);
