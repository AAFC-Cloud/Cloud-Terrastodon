use crate::OperationAuthorizationDecisionResponse;
use facet::Facet;
use jiff::Timestamp;
use uuid::Uuid;

/// Append-only event recorded in an [`crate::OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationDecisionLogEntry {
    /// One atomic, replayable review. Denials are evidence, never standing rules.
    ReviewSubmitted {
        transaction_id: Uuid,
        /// Charged atomically with publication of the child grants.
        #[facet(default)]
        parent_uses: Vec<Uuid>,
        responses: Vec<OperationAuthorizationDecisionResponse>,
    },
    /// All resource grants needed for one admitted occurrence.
    PermitsUsed {
        permit_ids: Vec<Uuid>,
        operation: String,
        used_at: Timestamp,
    },
    /// A permit or denial was recorded for an operation.
    DecisionRecorded(OperationAuthorizationDecisionResponse),
    /// Audit evidence for a rejected invocation. Never a rule for a future request.
    CallDenied(crate::OperationAuthorizationDenyDetails),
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
