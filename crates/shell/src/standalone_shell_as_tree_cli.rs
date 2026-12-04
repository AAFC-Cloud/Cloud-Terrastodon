use facet::Facet;

/// Display the preceding value as an expandable tree, or as Facet Pretty in a terminal.
#[derive(Facet)]
pub struct StandaloneShellAsTreeArgs {}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellAsTreeArgs, ask_by_default: false, effects = []);
