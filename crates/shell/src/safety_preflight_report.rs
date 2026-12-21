use crate::SafetyPreflightStage;
use facet::Facet;
/// Read-only policy inspection for an expression.
#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct SafetyPreflightReport {
    pub stages: Vec<SafetyPreflightStage>,
}
cloud_terrastodon_registry::register_thing!(SafetyPreflightReport);
