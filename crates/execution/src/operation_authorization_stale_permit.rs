use facet::Facet;
use jiff::Timestamp;
use uuid::Uuid;

/// A previously granted permit whose approved action subspace snapshot no
/// longer covers the operation's current transitive effects or child calls.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct OperationAuthorizationStalePermit {
    pub permit_id: Uuid,
    pub granted_at: Timestamp,
    pub drift_diagnostic: String,
}

impl OperationAuthorizationStalePermit {
    /// Format a user-facing notice explaining why re-approval is required.
    pub fn format_notice(&self) -> String {
        format!(
            "Operation definition changed since you permitted this on {}: {}",
            self.granted_at, self.drift_diagnostic
        )
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationStalePermit);
