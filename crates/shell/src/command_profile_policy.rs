use crate::AgentApprovalPolicy;
use crate::CommandProfile;
use crate::ShellRuleEntry;
use crate::agent_command_gate::AgentCommandGate;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use eyre::Result;
use jiff::Timestamp;
use std::collections::BTreeMap;
use teamy_cancellation::CancellationToken;

/// Executable [`OperationAuthorizationPolicy`] combining a [`CommandProfile`],
/// active `ct` shell rules, and an [`OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone)]
pub struct CommandProfilePolicy {
    profile: CommandProfile,
    base_rules: Vec<ShellRuleEntry>,
    command_gates: BTreeMap<String, AgentCommandGate>,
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
            command_gates: BTreeMap::new(),
            profile,
            base_rules,
            decision_log,
        }
    }

    /// Apply saved agent restrictions alongside the host's chosen profile.
    pub(crate) fn for_agent(
        profile: CommandProfile,
        policy: &AgentApprovalPolicy,
        decision_log: OperationAuthorizationDecisionLog,
    ) -> Result<Self> {
        let mut result = Self::new(profile, policy.shell_rules().to_vec(), decision_log);
        result.command_gates = policy.command_gates()?;
        Ok(result)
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
            let mut restricted;
            let profile = if request.effective_caller().is_human() {
                &self.profile
            } else {
                match self.command_gates.get(&request.operation) {
                    Some(AgentCommandGate::Deny) => {
                        return Ok(request.deny(
                            Timestamp::now(),
                            format!("{} is denied by command gate", request.operation),
                        ));
                    }
                    Some(AgentCommandGate::RequireReview) => {
                        restricted = self.profile.clone();
                        restricted.force_ask = true;
                        &restricted
                    }
                    Some(AgentCommandGate::SkipDefaults) => {
                        restricted = self.profile.clone();
                        restricted.read_only_subspaces_permitted = false;
                        restricted.rules.clear();
                        &restricted
                    }
                    None => &self.profile,
                }
            };
            CancellationToken::new()
                .with_async_scope(async |cancellation| {
                    profile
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
    fn enforces_agent_profile(&self) -> bool {
        self.baseline_valid
    }

    fn preview<'a>(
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
