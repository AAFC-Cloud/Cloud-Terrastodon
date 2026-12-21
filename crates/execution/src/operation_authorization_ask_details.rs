use crate::OperationAuthorizationStalePermit;
use facet::Facet;
use jiff::Timestamp;

/// Diagnostic context attached when an authorization policy requires
/// interactive user approval before executing an operation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub struct OperationAuthorizationAskDetails {
    /// A rule requires a fresh answer bound to this precise attempt.
    #[facet(default)]
    pub requires_confirmation: bool,
    #[facet(default)]
    pub reason: Option<String>,
    #[facet(default)]
    pub stale_permit: Option<OperationAuthorizationStalePermit>,
    #[facet(default)]
    pub last_granted_at: Option<Timestamp>,
}

impl OperationAuthorizationAskDetails {
    /// Format a human-readable diagnostic explaining why approval is required.
    ///
    /// Surfaces any stale-permit drift notice first, then any explicit reason,
    /// and finally a fallback approval message.
    pub fn format_diagnostic(&self, operation: &str) -> String {
        match (&self.stale_permit, &self.reason) {
            (Some(stale), Some(reason)) => format!(
                "Operation `{operation}` requires approval: {} ({reason})",
                stale.format_notice()
            ),
            (Some(stale), None) => format!(
                "Operation `{operation}` requires approval: {}",
                stale.format_notice()
            ),
            (None, Some(reason)) => {
                format!("Operation `{operation}` requires approval: {reason}")
            }
            (None, None) => match self.last_granted_at {
                Some(last_granted_at) => format!(
                    "Operation `{operation}` requires approval (last permitted on {last_granted_at})"
                ),
                None => format!("Operation `{operation}` requires approval"),
            },
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationAskDetails);
