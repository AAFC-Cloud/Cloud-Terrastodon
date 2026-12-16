use facet::Facet;
/// Request authorization to release this exact projection.
#[derive(Clone, Facet)]
pub struct DiscloseCommand {}
cloud_terrastodon_registry::register_thing!(DiscloseCommand);
cloud_terrastodon_registry::register_agent_command!(DiscloseCommand, ask_by_default: true, effects = []);
