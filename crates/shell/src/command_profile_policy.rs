use crate::CommandProfile;
use crate::ShellRuleEntry;
use crate::agent_rule_catalog::AgentRuleCatalog;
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
    baseline_valid: bool,
    decision_log: OperationAuthorizationDecisionLog,
}

impl CommandProfilePolicy {
    pub fn new(
        profile: CommandProfile,
        base_rules: Vec<ShellRuleEntry>,
        decision_log: OperationAuthorizationDecisionLog,
    ) -> Self {
        Self {
            baseline_valid: AgentRuleCatalog::baseline_valid(&base_rules),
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
            if !request.effective_caller().is_human() && !self.baseline_valid {
                return Ok(request.deny(
                    Timestamp::now(),
                    "Missing or invalid mandatory authorization baseline".into(),
                ));
            }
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
