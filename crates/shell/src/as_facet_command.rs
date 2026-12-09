use facet::Facet;

/// Select Facet Pretty for the pipeline's display output.
#[derive(Clone, Facet)]
pub struct AsFacetCommand {}

cloud_terrastodon_registry::register_agent_command!(
    AsFacetCommand,
    ask_by_default: false,
    effects = [],
);
