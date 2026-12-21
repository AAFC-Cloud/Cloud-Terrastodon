use facet::Facet;

#[derive(Clone, Facet)]
pub struct JobListCommand {}

cloud_terrastodon_registry::register_thing!(JobListCommand);
cloud_terrastodon_registry::register_agent_command!(JobListCommand, effects = [Read]);
