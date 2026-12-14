use facet::Facet;

#[derive(Clone, Facet)]
pub struct JobListCommand {}

cloud_terrastodon_registry::register_thing!(JobListCommand);
cloud_terrastodon_registry::register_agent_command!(JobListCommand, ask_by_default: false, effects = [Read]);
