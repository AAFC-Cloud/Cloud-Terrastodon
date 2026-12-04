use facet::Facet;

/// Select Facet Pretty for the pipeline's display output.
#[derive(Facet)]
pub struct StandaloneShellAsFacetArgs {}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellAsFacetArgs,
    ask_by_default: false,
    effects = [],
);
