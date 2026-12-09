use facet::Facet;

/// Display the preceding value using the available interactive view.
#[derive(Clone, Facet)]
pub struct AsRichCommand {}

cloud_terrastodon_registry::register_agent_command!(AsRichCommand, ask_by_default: false, effects = []);
