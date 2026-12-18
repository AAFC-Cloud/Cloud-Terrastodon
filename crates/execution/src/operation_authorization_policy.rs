use crate::ExecutionFuture;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionRequest;

/// Asynchronous policy evaluated before executing an operation.
pub trait OperationAuthorizationPolicy: Send + Sync {
    /// Whether this layer enforces the host's agent permissions, including the
    /// mandatory baseline. An unrelated restriction cannot supply that authority.
    fn enforces_agent_profile(&self) -> bool {
        false
    }

    /// Preview a hypothetical call without prompting or spending a grant.
    /// Interactive policies must return a pending Ask directly. Every policy
    /// must define this independently of its consuming admission method.
    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision>;

    /// Check a proposed call before dispatch without spending a permit.
    /// Interactive policies may suspend for review at this boundary.
    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.preview(request)
    }

    /// Evaluate whether the requested operation should be permitted, denied,
    /// sent for interactive approval, or left to another policy.
    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision>;
}
