use crate::ExecutionFuture;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionRequest;

/// Asynchronous policy evaluated before executing an operation.
pub trait OperationAuthorizationPolicy: Send + Sync {
    /// Check a proposed call before dispatch. Stateful policies must override
    /// this method so checking a proposal never spends a permit.
    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.evaluate(request)
    }

    /// Evaluate whether the requested operation should be permitted, denied,
    /// sent for interactive approval, or left to another policy.
    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision>;
}
