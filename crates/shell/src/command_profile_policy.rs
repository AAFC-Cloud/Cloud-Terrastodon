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
    enforces_agent_profile: bool,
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
            enforces_agent_profile: false,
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
        let mut profile = profile;
        profile.deny_writes |= policy.settings.read_only;
        profile.force_ask |= policy.settings.force_approval;
        let mut result = Self::new(profile, policy.shell_rules().to_vec(), decision_log);
        result.command_gates = policy.command_gates()?;
        result.enforces_agent_profile = true;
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
            let mut defaults = true;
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
                        defaults = false;
                        &self.profile
                    }
                    None => &self.profile,
                }
            };
            CancellationToken::new()
                .with_async_scope(async |cancellation| {
                    profile
                        .evaluate_with_defaults(
                            request,
                            &self.base_rules,
                            Some(&self.decision_log),
                            consume,
                            Timestamp::now(),
                            &cancellation,
                            defaults,
                        )
                        .await
                })
                .await
        })
    }
}

impl OperationAuthorizationPolicy for CommandProfilePolicy {
    fn enforces_agent_profile(&self) -> bool {
        self.enforces_agent_profile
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
#[tokio::test]
async fn saved_ask_keeps_profile_restrictions_over_standing_grants() -> Result<()> {
    use crate::AgentApprovalRule;
    use crate::AgentApprovalStore;
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecision as D;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::ReviewResponseDraft;
    let dir = tempfile::tempdir()?;
    let store = AgentApprovalStore::new(dir.path().into());
    store.set(&"echo".parse()?, AgentApprovalRule::Ask)?;
    let stage = "echo hello"
        .parse::<CloudTerrastodonShellExpression>()?
        .review_read_only()?
        .remove(0);
    let request = stage.to_decision_request(
        ExecutionOrigin::Agent,
        cloud_terrastodon_execution::OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-1")
            .with_tool_call_id("call-1"),
    );
    let log = OperationAuthorizationDecisionLog::in_memory();
    let ReviewResponseDraft::Permit(mut draft) = ReviewResponseDraft::allow_once(&request)? else {
        panic!()
    };
    draft.scope = OperationAuthorizationScope::Global;
    let permit = draft.into_permit_details(&request, Timestamp::now())?;
    let id = permit.permit_id;
    log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
    for (rule, deny) in [("deny --reason blocked", true), ("require-review", false)] {
        let mut profile = CommandProfile::read_only_core()?;
        profile.rules.push(ShellRuleEntry {
            id: "custom".parse()?,
            expression: rule.parse()?,
        });
        let policy = CommandProfilePolicy::for_agent(profile, &store.load()?, log.clone())?;
        for d in [
            policy.preview(&request).await?,
            policy.evaluate(&request).await?,
        ] {
            assert!(matches!((deny, d), (true, D::Deny(_)) | (false, D::Ask(_))));
        }
    }
    assert_eq!(log.usage_count(id)?, 0);
    Ok(())
}
