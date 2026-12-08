use crate::OperationAuthorizationScope;
use facet::Facet;
use jiff::Timestamp;

/// Recorded or policy-generated denial for an operation invocation.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct OperationAuthorizationDenyDetails {
    pub decided_at: Timestamp,
    pub operation: String,
    pub reason: String,
    pub scope: OperationAuthorizationScope,
    #[facet(default)]
    pub rule_id: Option<String>,
}

impl OperationAuthorizationDenyDetails {
    /// Format a human-readable diagnostic describing why the operation was denied.
    pub fn format_diagnostic(&self) -> String {
        match &self.rule_id {
            Some(rule_id) => format!(
                "Operation `{}` denied by rule `{rule_id}` (scope: {}): {}",
                self.operation, self.scope, self.reason
            ),
            None => format!(
                "Operation `{}` denied (scope: {}): {}",
                self.operation, self.scope, self.reason
            ),
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationDenyDetails);
