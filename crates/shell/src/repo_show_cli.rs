use facet::Facet;

/// Show the configured source root.
#[derive(Debug, Facet)]
pub struct RepoShowArgs {
    /// Named Git checkout (location only). Omit for Cloud Terrastodon.
    #[facet(figue::named, default)]
    pub name: Option<String>,
}
cloud_terrastodon_registry::register_thing!(RepoShowArgs);
cloud_terrastodon_registry::register_agent_command!(RepoShowArgs, ask_by_default: false, effects = [Read]);
