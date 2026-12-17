use crate::AgentRuleId;
use crate::CloudTerrastodonShellExpression;
use crate::RuleEvaluationContext;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationAskDetails;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use eyre::Result;
use eyre::WrapErr;
use jiff::Timestamp;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;

/// Evaluates ordered `ct` shell authorization rules in isolated subshells,
/// enforcing deny-overrides-permit semantics and optional decision-log fallback.
#[derive(Debug, Clone)]
pub struct ShellRuleEngine {
    // Private fields preserve rule evaluation invariants and fallback composition.
    rules: Vec<ShellRuleEntry>,
    decision_log: Option<OperationAuthorizationDecisionLog>,
    ask_on_abstain: bool,
}

impl ShellRuleEngine {
    /// Construct a rule engine from an explicit ordered list of validated rules.
    pub fn new(rules: Vec<ShellRuleEntry>) -> Self {
        Self {
            rules,
            decision_log: None,
            ask_on_abstain: false,
        }
    }

    /// Construct a rule engine preloaded with the shipped `built-in:` `ct` shell rules.
    pub fn with_shipped_built_ins() -> Result<Self> {
        let entries = ShellRuleExpression::shipped_built_ins()?
            .into_iter()
            .map(|(id, _, _, expression)| {
                let id: AgentRuleId = id.parse()?;
                eyre::Ok(ShellRuleEntry { id, expression })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self::new(entries))
    }

    /// The same mandatory expression guards direct chat leaves and prepared pipelines.
    pub(crate) fn chat_baseline() -> Result<ShellRuleEntry> {
        Self::with_shipped_built_ins()?
            .rules
            .into_iter()
            .find(|r| r.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID)
            .ok_or_else(|| eyre::eyre!("Missing mandatory chat baseline"))
    }
    pub(crate) fn check_chat_scope(
        request: &OperationAuthorizationDecisionRequest,
        store: Option<&crate::AgentApprovalStore>,
    ) -> Result<()> {
        let engine = Self::new(vec![Self::chat_baseline()?]);
        if let OperationAuthorizationDecision::Deny(d) =
            futures::executor::block_on(engine.inspect(request))?
        {
            // An explicit exception requires an enabled rule and a positive result.
            if let Some(store) = store {
                let policy = store.load()?;
                let active = policy.shell_rule_engine()?.with_decision_log(
                    OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?,
                );
                if matches!(
                    futures::executor::block_on(active.inspect(request))?,
                    OperationAuthorizationDecision::Permit(_)
                ) {
                    return Ok(());
                }
            }
            eyre::bail!("{}", d.reason);
        }
        Ok(())
    }
    /// Attach an [`OperationAuthorizationDecisionLog`] evaluated whenever all rules abstain.
    pub fn with_decision_log(mut self, log: OperationAuthorizationDecisionLog) -> Self {
        self.decision_log = Some(log);
        self
    }

    /// Configure whether abstaining without an attached decision log returns
    /// [`OperationAuthorizationDecision::Ask`] instead of [`OperationAuthorizationDecision::Abstain`].
    pub fn ask_by_default(mut self, value: bool) -> Self {
        self.ask_on_abstain = value;
        self
    }

    /// Borrow the configured authorization rules in evaluation order.
    pub fn rules(&self) -> &[ShellRuleEntry] {
        &self.rules
    }

    /// Evaluate `request` against all configured rules at deterministic instant `now`.
    ///
    /// Each rule runs in a fresh isolated variable workspace seeded with `$request`.
    /// An explicit `deny` short-circuits immediately; an explicit `permit` is retained
    /// while remaining rules continue running so any later `deny` still wins.
    pub async fn evaluate_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        self.decide_at(request, now, cancellation, true).await
    }

    async fn decide_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
        consume: bool,
    ) -> Result<OperationAuthorizationDecision> {
        if let Some(deny) = request.revoked_denial(now) {
            return Ok(deny);
        }
        let decision = self.evaluate_rules(request, now, cancellation).await?;
        if matches!(decision, OperationAuthorizationDecision::Deny(_)) {
            return Ok(decision);
        }
        let grants = match &decision {
            OperationAuthorizationDecision::Permit(p) => p.resource_grants.as_slice(),
            _ => &[],
        };
        if let Some(log) = &self.decision_log {
            if matches!(decision, OperationAuthorizationDecision::Permit(_))
                && request.resource_ask(grants).is_none()
            {
                if let deny @ OperationAuthorizationDecision::Deny(_) =
                    log.inspect_at(request, now)?
                {
                    return Ok(deny);
                }
                return Ok(decision);
            }
            return if consume {
                log.evaluate_at(request, now)
            } else {
                log.inspect_at(request, now)
            };
        }
        if let Some(ask) = request.resource_ask(grants) {
            return Ok(ask);
        }
        if self.ask_on_abstain && matches!(decision, OperationAuthorizationDecision::Abstain) {
            return Ok(OperationAuthorizationDecision::Ask(
                OperationAuthorizationAskDetails::default(),
            ));
        }
        Ok(decision)
    }
    pub(crate) async fn evaluate_rules(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        let mut permitted: Option<Box<OperationAuthorizationPermitDetails>> = None;

        // Check the chat baseline last so it can distinguish an explicit
        // chat grant from a generic command permit. Denials still short-circuit.
        let mut chat_access = false;
        let baseline = |e: &&ShellRuleEntry| e.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID;
        for entry in self
            .rules
            .iter()
            .filter(|e| !baseline(e))
            .chain(self.rules.iter().filter(baseline))
        {
            cancellation.bail_if_cancelled()?;
            let rule_context = RuleEvaluationContext::new(
                request.clone(),
                Some(entry.id.as_str().to_owned()),
                now,
            );
            if chat_access && entry.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID {
                rule_context.grant_chat_access();
            }
            let mut variables = rule_context.seed_variables()?;
            let expression = CloudTerrastodonShellExpression::parse_cached_rule_expression(
                entry.expression.as_str(),
            )
            .wrap_err_with(|| format!("parsing authorization rule `{}`", entry.id))?;
            expression
                .invoke_in_rule_evaluation(cancellation, &mut variables, &rule_context)
                .await
                .wrap_err_with(|| format!("evaluating authorization rule `{}`", entry.id))?;

            chat_access |= rule_context.has_chat_access();
            match rule_context.decision()? {
                Some(OperationAuthorizationDecisionResponse::Deny(deny)) => {
                    return Ok(OperationAuthorizationDecision::Deny(deny));
                }
                Some(OperationAuthorizationDecisionResponse::Permit(permit))
                    if permitted.as_ref().is_none_or(|prior| {
                        request.resource_ask(&prior.resource_grants).is_some()
                            && request.resource_ask(&permit.resource_grants).is_none()
                    }) =>
                {
                    permitted = Some(permit);
                }
                Some(OperationAuthorizationDecisionResponse::Permit(_)) | None => {}
            }
        }

        if let Some(permit) = permitted {
            return Ok(OperationAuthorizationDecision::Permit(permit));
        }

        Ok(OperationAuthorizationDecision::Abstain)
    }
}

impl OperationAuthorizationPolicy for ShellRuleEngine {
    fn inspect<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            CancellationToken::new()
                .with_async_scope(async |cancellation| {
                    self.decide_at(request, Timestamp::now(), &cancellation, false)
                        .await
                })
                .await
        })
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            CancellationToken::new()
                .with_async_scope(async |cancellation| {
                    self.evaluate_at(request, Timestamp::now(), &cancellation)
                        .await
                })
                .await
        })
    }
}
