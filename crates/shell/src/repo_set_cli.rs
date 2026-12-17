use facet::Facet;
use std::path::PathBuf;

/// Choose the Cloud Terrastodon checkout or record a named Git location.
#[derive(Debug, Facet)]
pub struct RepoSetArgs {
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Named Git checkout (location only). Omit for Cloud Terrastodon.
    #[facet(figue::named, default)]
    pub name: Option<String>,
}
cloud_terrastodon_registry::register_thing!(RepoSetArgs);
cloud_terrastodon_registry::register_agent_command!(RepoSetArgs, ask_by_default: true, effects = [Write]);
