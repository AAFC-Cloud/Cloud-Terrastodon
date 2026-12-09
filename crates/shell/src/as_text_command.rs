use facet::Facet;

/// Display the preceding value using its terminal text renderer.
#[derive(Clone, Facet)]
pub struct AsTextCommand {}

cloud_terrastodon_registry::register_agent_command!(AsTextCommand, ask_by_default: false, effects = []);
