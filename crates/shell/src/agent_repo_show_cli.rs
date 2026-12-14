use facet::Facet;

/// Show the configured source root.
#[derive(Debug, Facet)]
pub struct AgentRepoShowArgs {}
cloud_terrastodon_registry::register_thing!(AgentRepoShowArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRepoShowArgs, ask_by_default: false, effects = [Read]);
