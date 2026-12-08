use crate::ExecutionFuture;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionRequest;

/// Asynchronous policy evaluated before executing an operation.
pub trait OperationAuthorizationPolicy: Send + Sync {
    /// Evaluate whether the requested operation should be permitted, denied,
    /// sent for interactive approval, or left to another policy.
    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision>;
}
