use facet::Facet;

#[derive(Clone, Facet)]
pub struct StreamListCommand {}

cloud_terrastodon_registry::register_thing!(StreamListCommand);
cloud_terrastodon_registry::register_agent_command!(StreamListCommand, ask_by_default: false, effects = [Read]);
