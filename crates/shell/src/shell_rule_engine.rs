use crate::AgentRuleId;
use crate::CloudTerrastodonShellExpression;
use crate::CommandProfileId;
use crate::RuleContribution;
use crate::RuleEvaluationContext;
use crate::RuleEvaluationOutcome;
use crate::RuleVerdict;
use crate::ShellRuleEntry;
use crate::ShellRuleExpression;
use crate::rule_evaluation_trace::RuleEvaluationTrace;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::OperationAuthorizationAskDetails;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use eyre::Result;
use eyre::WrapErr;
use jiff::Timestamp;
use std::ops::ControlFlow;
use std::ops::ControlFlow::Break;
use std::ops::ControlFlow::Continue;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;

tokio::task_local! {
    // Observation is local to one evaluation. Never include argument values.
    static EXPLANATION: std::cell::RefCell<RuleEvaluationTrace>;
}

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
    pub(crate) async fn explain<T>(
        evaluation: impl Future<Output = T>,
    ) -> (T, Vec<RuleContribution>) {
        let (result, trace) = Self::explain_audited(evaluation).await;
        (result, trace.contributions)
    }

    pub(crate) async fn explain_audited<T>(
        evaluation: impl Future<Output = T>,
    ) -> (T, RuleEvaluationTrace) {
        EXPLANATION
            .scope(Default::default(), async {
                let result = evaluation.await;
                (result, EXPLANATION.with(std::cell::RefCell::take))
            })
            .await
    }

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
            .map(|(id, revision, _, expression)| {
                let id: AgentRuleId = id.parse()?;
                eyre::Ok(ShellRuleEntry {
                    id,
                    expression,
                    revision: Some(revision),
                })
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
        profile: Option<&CommandProfileId>,
    ) -> Result<()> {
        let engine = Self::new(vec![Self::chat_baseline()?]);
        if let OperationAuthorizationDecision::Deny(d) =
            futures::executor::block_on(engine.inspect(request))?
        {
            // An explicit exception requires an enabled rule and a positive result.
            if let Some(store) = store {
                let mut policy = store.load()?;
                if let Some(profile) = profile {
                    policy.select_profile(profile)?;
                }
                let active = policy.shell_rule_engine()?.with_decision_log(
                    OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?,
                );
                let (result, trace) =
                    futures::executor::block_on(Self::explain_audited(active.inspect(request)));
                if matches!(result?, OperationAuthorizationDecision::Permit(_)) {
                    return Ok(());
                }
                // Chat scope is enforced before ChatReview can admit the
                // proposal. Preserve the rejected attempt at that boundary.
                // This trace describes the attempted exception policy, not the
                // separate initial baseline rejection or an admission receipt.
                store.history().record_audited(
                    &AuthorizationDecisionRequest::execution(request.clone()),
                    policy.active_profile_id(),
                    RuleVerdict::Deny,
                    trace,
                    crate::RuleCheckMode::ChatScopeRejection,
                );
            }
            eyre::bail!("{}", d.format_diagnostic());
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

    pub(crate) async fn decide_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
        consume: bool,
    ) -> Result<OperationAuthorizationDecision> {
        if let Some(deny) = request.revoked_denial(now) {
            return Ok(deny);
        }
        let tagged = AuthorizationDecisionRequest::execution(request.clone());
        let decision = self.evaluate_rules(&tagged, now, cancellation).await?;
        match Self::resolve(request, now, self.decision_log.as_ref(), consume, decision)? {
            Break(final_decision) => Ok(final_decision),
            Continue(Some(ask)) => Ok(OperationAuthorizationDecision::Ask(ask)),
            Continue(None) if self.ask_on_abstain => {
                Ok(OperationAuthorizationDecision::Ask(Default::default()))
            }
            Continue(None) => Ok(OperationAuthorizationDecision::Abstain),
        }
    }

    /// Only a genuine lack of matching authority continues to a surface's
    /// default. A stale grant, an explicit review or a missing right stops here.
    pub(crate) fn resolve(
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        log: Option<&OperationAuthorizationDecisionLog>,
        consume: bool,
        decision: OperationAuthorizationDecision,
    ) -> Result<ControlFlow<OperationAuthorizationDecision, Option<OperationAuthorizationAskDetails>>>
    {
        use OperationAuthorizationDecision as D;
        if let Some(deny) = request.revoked_denial(now) {
            return Ok(Break(deny));
        }
        match &decision {
            D::Deny(_) => return Ok(Break(decision)),
            D::Ask(_) => {
                return Self::confirmation(request, now, log, consume, decision).map(Break);
            }
            D::Permit(grant) if request.resource_ask(&grant.resource_grants).is_none() => {
                if let Some(log) = log
                    && let denial @ D::Deny(_) = log.inspect_at(request, now)?
                {
                    return Ok(Break(denial));
                }
                return Ok(Break(decision));
            }
            D::Permit(_) | D::Abstain => {}
        }
        let missing = request.resource_ask(&[]);
        let Some(log) = log else {
            return Ok(missing.map_or(Continue(None), Break));
        };
        let logged = if consume {
            log.evaluate_at(request, now)?
        } else {
            log.inspect_at(request, now)?
        };
        Ok(match logged {
            D::Ask(ask) if missing.is_none() && ask.stale_permit.is_none() => Continue(Some(ask)),
            other => Break(other),
        })
    }

    fn confirmation(
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        log: Option<&OperationAuthorizationDecisionLog>,
        consume: bool,
        required: OperationAuthorizationDecision,
    ) -> Result<OperationAuthorizationDecision> {
        if let Some(log) = log {
            if let deny @ OperationAuthorizationDecision::Deny(_) = log.inspect_at(request, now)? {
                return Ok(deny);
            }
            if request.scope_context.attempt_id.is_some()
                && let answer @ (OperationAuthorizationDecision::Permit(_)
                | OperationAuthorizationDecision::Deny(_)) =
                    log.cell_confirmation_at(request, now, consume)?
            {
                return Ok(answer);
            }
        }
        Ok(required)
    }

    // Both live checks and the read-only inspector use the same isolated
    // expression evaluator. Applying precedence and consuming grants belong
    // exclusively to the live policy.
    pub(crate) async fn evaluate_expression(
        id: &AgentRuleId,
        source: &ShellRuleExpression,
        request: &AuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
        chat_access: bool,
    ) -> Result<(Option<OperationAuthorizationDecision>, bool)> {
        let context =
            RuleEvaluationContext::new(request.clone(), Some(id.as_str().to_owned()), now);
        if chat_access && id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID {
            context.grant_chat_access();
        }
        let mut variables = context.seed_variables()?;
        let expression =
            CloudTerrastodonShellExpression::parse_cached_rule_expression(source.as_str())
                .wrap_err_with(|| format!("parsing authorization rule `{id}`"))?;
        expression
            .invoke_in_rule_evaluation(cancellation, &mut variables, &context)
            .await
            .wrap_err_with(|| format!("evaluating authorization rule `{id}`"))?;
        Ok((context.decision()?, context.has_chat_access()))
    }

    pub(crate) async fn evaluate_rules(
        &self,
        request: &AuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<OperationAuthorizationDecision> {
        let mut required = None;
        let mut permitted: Option<Box<OperationAuthorizationPermitDetails>> = None;

        // Check the chat baseline last so it can distinguish an explicit
        // chat grant from a generic command permit. Denials still short-circuit.
        let mut chat_access = false;
        let baseline = |e: &&ShellRuleEntry| e.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID;
        let ordered = || {
            self.rules
                .iter()
                .filter(|entry| !baseline(entry))
                .chain(self.rules.iter().filter(baseline))
        };
        let _ = EXPLANATION.try_with(|trace| trace.borrow_mut().begin(ordered()));
        for (index, entry) in ordered().enumerate() {
            cancellation.bail_if_cancelled()?;
            let evaluated = Self::evaluate_expression(
                &entry.id,
                &entry.expression,
                request,
                now,
                cancellation,
                chat_access,
            )
            .await;
            let _ = EXPLANATION.try_with(|trace| {
                let outcome = match &evaluated {
                    Ok((Some(decision), _)) => RuleVerdict::from(decision).into(),
                    Ok((None, _)) => RuleEvaluationOutcome::Abstain,
                    Err(_) if cancellation.is_cancelled() => RuleEvaluationOutcome::Cancelled,
                    Err(_) => RuleEvaluationOutcome::Error,
                };
                trace.borrow_mut().outcome(index, outcome);
            });
            let (contribution, granted) = evaluated?;
            chat_access |= granted;
            let _ = EXPLANATION.try_with(|trace| {
                if let Some(decision) = &contribution
                    && !matches!(decision, OperationAuthorizationDecision::Abstain)
                {
                    trace.borrow_mut().contributions.push(RuleContribution {
                        id: entry.id.clone(),
                        verdict: RuleVerdict::from(decision),
                    });
                }
            });
            match contribution {
                Some(OperationAuthorizationDecision::Deny(mut deny)) => {
                    // Chat rejections can be shared with the model. Saved rules
                    // may contain literal values from other invocations.
                    if request.effective_caller().chat_id().is_none() {
                        deny.rule_definition =
                            Some(entry.expression.diagnostic_definition().into());
                    }
                    return Ok(OperationAuthorizationDecision::Deny(deny));
                }
                Some(OperationAuthorizationDecision::Permit(permit))
                    if permitted.as_ref().is_none_or(|prior| {
                        request.resource_ask(&prior.resource_grants).is_some()
                            && request.resource_ask(&permit.resource_grants).is_none()
                    }) =>
                {
                    permitted = Some(permit);
                }
                Some(ask @ OperationAuthorizationDecision::Ask(_)) => required = Some(ask),
                Some(
                    OperationAuthorizationDecision::Permit(_)
                    | OperationAuthorizationDecision::Abstain,
                )
                | None => {}
            }
        }

        if let Some(ask) = required {
            return Ok(ask);
        }
        if let Some(permit) = permitted {
            return Ok(OperationAuthorizationDecision::Permit(permit));
        }

        Ok(OperationAuthorizationDecision::Abstain)
    }
}

impl OperationAuthorizationPolicy for ShellRuleEngine {
    fn preview<'a>(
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

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecision as Decision;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse as Response;
    use cloud_terrastodon_execution::ReviewResponseDraft;
    use uuid::Uuid;

    #[tokio::test]
    async fn denial_diagnostic_preserves_rule_literals_without_copying_request_values() -> Result<()>
    {
        let expression = r#"if { echo true } { deny --reason "blocked {here}; still | quoted" }"#;
        let engine = ShellRuleEngine::new(vec![ShellRuleEntry {
            revision: None,
            id: "saved-rule".parse()?,
            expression: expression.parse()?,
        }]);
        let mut request = "echo private-input"
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .to_decision_request(ExecutionOrigin::Agent, Default::default());
        let Decision::Deny(denial) = engine.inspect(&request).await? else {
            eyre::bail!("expected saved rule to deny the request");
        };
        assert_eq!(denial.reason, "blocked {here}; still | quoted");
        let diagnostic = denial.format_diagnostic();
        assert!(diagnostic.contains(r#"deny --reason "blocked {here}; still | quoted""#));
        assert!(!diagnostic.contains("private-input"));
        assert!(!facet_json::to_string(&denial)?.contains("deny --reason"));

        request.caller = Some(CallerPrincipal::AgentChat {
            chat_id: "chat".into(),
        });
        let Decision::Deny(chat) = engine.inspect(&request).await? else {
            eyre::bail!("expected the same denial for chat");
        };
        assert_eq!(chat.reason, denial.reason);
        assert!(!chat.format_diagnostic().contains("deny --reason"));
        Ok(())
    }

    #[tokio::test]
    async fn require_review_is_explicit_and_a_fresh_answer_covers_only_its_attempt() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let now = Timestamp::UNIX_EPOCH;
                let stage = "echo hello"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_stages(None)?
                    .remove(0);
                let mut first =
                    stage.to_decision_request(ExecutionOrigin::Agent, Default::default());
                first.scope_context.attempt_id = Some(Uuid::new_v4());
                let mut second = first.clone();
                second.scope_context.attempt_id = Some(Uuid::new_v4());
                let log = OperationAuthorizationDecisionLog::in_memory();
                let build = |body: &[&str]| -> Result<_> {
                    let entries = body
                        .iter()
                        .enumerate()
                        .map(|(i, text)| {
                            Ok(ShellRuleEntry {
                                revision: None,
                                id: format!("test-{i}").parse()?,
                                expression: text.parse()?,
                            })
                        })
                        .collect::<Result<Vec<_>>>()?;
                    Ok(ShellRuleEngine::new(entries))
                };
                let permit = "permit --any-args";
                let ask = "require-review";
                let deny = "deny --reason blocked";
                assert!(matches!(
                    build(&["if { echo true } {}"])?
                        .evaluate_at(&first, now, &scope)
                        .await?,
                    Decision::Abstain
                ));
                for rules in [[permit, ask], [ask, permit]] {
                    assert!(matches!(
                        build(&rules)?.evaluate_at(&first, now, &scope).await?,
                        Decision::Ask(_)
                    ));
                }
                let ReviewResponseDraft::Permit(answer) = ReviewResponseDraft::allow_once(&second)?
                else {
                    unreachable!()
                };
                let grant = answer.into_permit_details(&second, now)?;
                let id = grant.permit_id;
                assert!(answer.into_permit_details(&first, now).is_err());
                assert!(
                    log.record_reviewed_decision(
                        &second,
                        Response::permit(grant.clone()),
                        &CallerPrincipal::AnonymousAgent,
                        &[]
                    )
                    .is_err()
                );
                log.record_reviewed_decision(
                    &second,
                    Response::permit(grant),
                    &CallerPrincipal::Human,
                    &[],
                )?;
                for rules in [
                    [deny, permit, ask],
                    [permit, ask, deny],
                    [ask, deny, permit],
                    [deny, ask, permit],
                    [permit, deny, ask],
                    [ask, permit, deny],
                ] {
                    assert!(matches!(
                        build(&rules)?
                            .with_decision_log(log.clone())
                            .evaluate_at(&second, now, &scope)
                            .await?,
                        Decision::Deny(_)
                    ));
                }
                assert_eq!(log.usage_count(id)?, 0);
                let policy = build(&[permit, ask])?.with_decision_log(log.clone());
                assert!(matches!(
                    policy.evaluate_at(&first, now, &scope).await?,
                    Decision::Ask(_)
                ));
                assert!(matches!(
                    policy.evaluate_at(&second, now, &scope).await?,
                    Decision::Permit(_)
                ));
                assert!(matches!(
                    policy.evaluate_at(&second, now, &scope).await?,
                    Decision::Ask(_)
                ));
                assert_eq!(log.usage_count(id)?, 1);
                Ok(())
            })
            .await
    }
}
