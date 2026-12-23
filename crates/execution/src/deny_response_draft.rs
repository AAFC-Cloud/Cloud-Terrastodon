use crate::DenyContinuationMode;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationDenyDetails;
use crate::OperationAuthorizationScope;
use facet::Facet;
use jiff::Timestamp;

/// Reviewer denial and continuation choice before recording the decision.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct DenyResponseDraft {
    #[facet(default)]
    pub continuation: DenyContinuationMode,
    pub reason: String,
    pub scope: OperationAuthorizationScope,
}

impl DenyResponseDraft {
    #[allow(
        clippy::wrong_self_convention,
        reason = "Review editors retain the draft after conversion"
    )]
    pub fn into_deny_details(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
    ) -> OperationAuthorizationDenyDetails {
        OperationAuthorizationDenyDetails {
            scope: self.scope.clone(),
            operation: request.operation.clone(),
            reason: self.reason.clone(),
            decided_at: now,
            rule_id: None,
            rule_definition: None,
        }
    }
}

cloud_terrastodon_registry::register_thing!(DenyResponseDraft);
