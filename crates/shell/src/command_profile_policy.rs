use crate::CommandProfile;
use crate::ShellRuleEntry;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use jiff::Timestamp;
use teamy_cancellation::CancellationToken;

/// Executable [`OperationAuthorizationPolicy`] combining a [`CommandProfile`],
/// active `ct` shell rules, and an [`OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone)]
pub struct CommandProfilePolicy {
    profile: CommandProfile,
    base_rules: Vec<ShellRuleEntry>,
    decision_log: OperationAuthorizationDecisionLog,
}

impl CommandProfilePolicy {
    pub fn new(
        profile: CommandProfile,
        base_rules: Vec<ShellRuleEntry>,
        decision_log: OperationAuthorizationDecisionLog,
    ) -> Self {
        Self {
            profile,
            base_rules,
            decision_log,
        }
    }

    pub fn profile(&self) -> &CommandProfile {
        &self.profile
    }

    fn decide<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
        consume: bool,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            CancellationToken::new()
                .with_async_scope(async |cancellation| {
                    self.profile
                        .evaluate_at(
                            request,
                            &self.base_rules,
                            Some(&self.decision_log),
                            consume,
                            Timestamp::now(),
                            &cancellation,
                        )
                        .await
                })
                .await
        })
    }
}

impl OperationAuthorizationPolicy for CommandProfilePolicy {
    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, false)
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, true)
    }
}
