use facet::Facet;

/// Display the preceding value using its terminal text renderer.
#[derive(Facet)]
pub struct StandaloneShellAsTextArgs {}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellAsTextArgs, ask_by_default: false, effects = []);
