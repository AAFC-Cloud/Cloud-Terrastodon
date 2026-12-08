use crate::OperationAuthorizationDecisionResponse;
use facet::Facet;
use jiff::Timestamp;
use uuid::Uuid;

/// Append-only event recorded in an [`crate::OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationDecisionLogEntry {
    /// A permit or denial was recorded for an operation.
    DecisionRecorded(OperationAuthorizationDecisionResponse),
    /// A previously granted permit was consumed by one invocation.
    PermitUsed {
        permit_id: Uuid,
        used_at: Timestamp,
        operation: String,
    },
    /// A previously granted permit was explicitly revoked.
    PermitRevoked {
        permit_id: Uuid,
        revoked_at: Timestamp,
        #[facet(default)]
        reason: Option<String>,
    },
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationDecisionLogEntry);
