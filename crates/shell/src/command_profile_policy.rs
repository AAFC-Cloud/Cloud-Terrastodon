use crate::AgentApprovalPolicy;
use crate::CommandProfile;
use crate::CommandProfileId;
use crate::RuleHistory;
use crate::RuleVerdict;
use crate::ShellRuleEngine;
use crate::ShellRuleEntry;
use crate::agent_rule_catalog::AgentRuleCatalog;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use eyre::Result;
use jiff::Timestamp;
use teamy_cancellation::CancellationToken;

/// Executable [`OperationAuthorizationPolicy`] combining a [`CommandProfile`],
/// active `ct` shell rules, and an [`OperationAuthorizationDecisionLog`].
#[derive(Debug, Clone)]
pub struct CommandProfilePolicy {
    profile: CommandProfile,
    base_rules: Vec<ShellRuleEntry>,
    baseline_valid: bool,
    enforces_agent_profile: bool,
    decision_log: OperationAuthorizationDecisionLog,
    history: Option<RuleHistory>,
}

impl CommandProfilePolicy {
    pub fn new(
        profile: CommandProfile,
        base_rules: Vec<ShellRuleEntry>,
        decision_log: OperationAuthorizationDecisionLog,
    ) -> Self {
        Self {
            baseline_valid: AgentRuleCatalog::baseline_valid(&base_rules)
                || AgentRuleCatalog::baseline_valid(&profile.rules),
            enforces_agent_profile: false,
            profile,
            base_rules,
            decision_log,
            history: None,
        }
    }

    /// Only live hosts opt into history. Hypothetical previews stay side-effect free.
    pub fn with_history(mut self, history: RuleHistory) -> Self {
        self.history = Some(history);
        self
    }

    /// Apply saved agent restrictions alongside the host's chosen profile.
    pub(crate) fn for_agent(
        profile: &CommandProfileId,
        policy: &AgentApprovalPolicy,
        decision_log: OperationAuthorizationDecisionLog,
    ) -> Result<Self> {
        let mut result = Self::new(policy.profile(profile)?, Vec::new(), decision_log);
        result.enforces_agent_profile = true;
        Ok(result)
    }

    pub fn profile(&self) -> &CommandProfile {
        &self.profile
    }

    fn admit<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
        consume: bool,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        let Some(history) = &self.history else {
            return self.decide(request, consume);
        };
        Box::pin(async move {
            let (result, trace) =
                ShellRuleEngine::explain_audited(self.decide(request, consume)).await;
            let decision = result?;
            history.record_audited(
                &AuthorizationDecisionRequest::execution(request.clone()),
                &self.profile.id,
                RuleVerdict::from(&decision),
                trace,
                if consume {
                    crate::RuleCheckMode::AdmissionEvaluate
                } else {
                    crate::RuleCheckMode::AdmissionInspect
                },
            );
            Ok(decision)
        })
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
    fn enforces_agent_profile(&self) -> bool {
        self.enforces_agent_profile
    }

    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.decide(request, false)
    }

    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, false)
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.admit(request, true)
    }
}
#[tokio::test]
async fn shell_vetoes_and_required_reviews_override_standing_grants() -> Result<()> {
    use crate::AgentApprovalStore;
    use crate::CloudTerrastodonShellExpression;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecision as D;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::ReviewResponseDraft;
    let dir = tempfile::tempdir()?;
    let store = AgentApprovalStore::new(dir.path().into());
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
        let mut saved = store.load()?;
        saved.add_shell_rule("custom", rule.parse()?)?;
        let policy =
            CommandProfilePolicy::for_agent(&CommandProfileId::default(), &saved, log.clone())?;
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
