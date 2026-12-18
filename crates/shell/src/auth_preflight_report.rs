use crate::AuthPreflightStage;
use facet::Facet;
/// Read-only policy inspection for an expression.
#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AuthPreflightReport {
    pub stages: Vec<AuthPreflightStage>,
}
cloud_terrastodon_registry::register_thing!(AuthPreflightReport);
