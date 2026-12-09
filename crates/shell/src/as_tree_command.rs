use facet::Facet;

/// Display the preceding value as an expandable tree, or as Facet Pretty in a terminal.
#[derive(Clone, Facet)]
pub struct AsTreeCommand {}

cloud_terrastodon_registry::register_agent_command!(AsTreeCommand, ask_by_default: false, effects = []);
