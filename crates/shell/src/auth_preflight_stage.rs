use cloud_terrastodon_execution::ResourceDescriptor;
use facet::Facet;
/// Read-only policy inspection for a planned command.
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AuthPreflightStage {
    pub command: String,
    pub operation: String,
    pub decision: String,
    pub reason: String,
    pub resources: Vec<ResourceDescriptor>,
    pub has_hidden_inputs: bool,
}
cloud_terrastodon_registry::register_thing!(AuthPreflightStage);
