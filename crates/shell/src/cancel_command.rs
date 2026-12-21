use facet::Facet;
/// Cancel the producer while preserving already accepted items.
#[derive(Clone, Facet)]
pub struct CancelCommand {}
cloud_terrastodon_registry::register_thing!(CancelCommand);
cloud_terrastodon_registry::register_agent_command!(
    CancelCommand,
    effects = [Write],
    requests = [],
    output_shape = String::SHAPE
);
