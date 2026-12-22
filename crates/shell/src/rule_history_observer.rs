use crate::RuleHistoryEntry;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use std::fmt::Debug;

/// A host's in-process view of recorded checks. Hidden inputs never leave
/// the authorization boundary through this interface. Implementations must
/// keep request values in memory only and cannot influence the decision.
pub trait RuleHistoryObserver: Debug + Send + Sync {
    fn checked(
        &self,
        entry: &RuleHistoryEntry,
        request: Option<&OperationAuthorizationDecisionRequest>,
    );
}
