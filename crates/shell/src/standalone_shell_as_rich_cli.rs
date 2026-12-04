use facet::Facet;

/// Display the preceding value using the available interactive view.
#[derive(Facet)]
pub struct StandaloneShellAsRichArgs {}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellAsRichArgs, ask_by_default: false, effects = []);
