use facet::Facet;
#[derive(Debug, Facet)]
pub struct RepoListArgs {}
cloud_terrastodon_registry::register_thing!(RepoListArgs);
cloud_terrastodon_registry::register_agent_command!(RepoListArgs, effects = [Read]);
