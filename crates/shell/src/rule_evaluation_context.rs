use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationAskDetails;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

/// Execution state for evaluating a single authorization rule inside the
/// isolated rule-evaluation subshell.
#[derive(Debug, Clone)]
pub struct RuleEvaluationContext {
    /// Candidate execution or result-disclosure request being inspected by the active rule.
    pub request: AuthorizationDecisionRequest,
    /// Stable identifier of the rule currently being evaluated, if named.
    pub rule_id: Option<String>,
    /// Deterministic evaluation instant stamped onto emitted decisions.
    pub now: Timestamp,
    // Kept private so each rule evaluation can record at most one terminal decision.
    // Only the explicit permit action and host may set this per-request bit.
    chat_access: Arc<AtomicBool>,
    decision: Arc<Mutex<Option<OperationAuthorizationDecision>>>,
}

impl RuleEvaluationContext {
    /// Create a fresh rule-evaluation context with no emitted decision.
    pub fn new(
        request: impl Into<AuthorizationDecisionRequest>,
        rule_id: Option<String>,
        now: Timestamp,
    ) -> Self {
        Self {
            request: request.into(),
            rule_id,
            now,
            chat_access: Arc::default(),
            decision: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn grant_chat_access(&self) {
        self.chat_access.store(true, Ordering::Relaxed);
    }
    pub(crate) fn has_chat_access(&self) -> bool {
        self.chat_access.load(Ordering::Relaxed)
    }

    /// Seed the reflected request and the grant from preceding rules separately.
    /// The grant belongs to this evaluation, never to the persisted request.
    pub fn seed_variables(&self) -> Result<ShellVariables> {
        let mut variables = ShellVariables::default();
        variables.set("request", CliOutput::facet(self.request.clone()))?;
        variables.set(
            "chat_access_granted",
            CliOutput::facet(self.has_chat_access()),
        )?;
        Ok(variables)
    }

    /// Record the terminal decision emitted by `permit` or `deny`.
    ///
    /// Returns an error if the rule already emitted a decision in this run.
    pub fn emit_decision(&self, response: OperationAuthorizationDecisionResponse) -> Result<()> {
        self.emit(match response {
            OperationAuthorizationDecisionResponse::Permit(p) => {
                OperationAuthorizationDecision::Permit(p)
            }
            OperationAuthorizationDecisionResponse::Deny(d) => {
                OperationAuthorizationDecision::Deny(d)
            }
        })
    }

    pub(crate) fn require_review(&self) -> Result<()> {
        self.emit(OperationAuthorizationDecision::Ask(
            OperationAuthorizationAskDetails {
                requires_confirmation: true,
                reason: Some(format!(
                    "Rule {} requires review for this attempt",
                    self.rule_id.as_deref().unwrap_or("unnamed")
                )),
                ..Default::default()
            },
        ))
    }

    fn emit(&self, response: OperationAuthorizationDecision) -> Result<()> {
        let mut guard = self
            .decision
            .lock()
            .map_err(|_| eyre!("rule evaluation decision lock was poisoned"))?;
        ensure!(
            guard.is_none(),
            "rule already emitted a decision during this evaluation"
        );
        *guard = Some(response);
        Ok(())
    }

    /// Return the decision emitted during this rule evaluation, if any.
    pub fn decision(&self) -> Result<Option<OperationAuthorizationDecision>> {
        let guard = self
            .decision
            .lock()
            .map_err(|_| eyre!("rule evaluation decision lock was poisoned"))?;
        Ok(guard.clone())
    }

    /// Return whether a decision has already been emitted during this rule run.
    pub fn has_decision(&self) -> bool {
        self.decision.lock().is_ok_and(|guard| guard.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::RuleEvaluationContext;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecision;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
    use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use eyre::Result;
    use jiff::Timestamp;

    fn sample_request() -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: "example::Operation".to_owned(),
            argument_shapes: vec!["example::Operation".to_owned()],
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: None,
            origin: ExecutionOrigin::Agent,
            scope_context: OperationAuthorizationScopeContext::default(),
            parent_permit: None,
        }
    }

    #[tokio::test]
    async fn rules_resolve_registered_calls_on_both_sides_of_a_comparison() -> Result<()> {
        use crate::CloudTerrastodonShellExpression;
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
        use teamy_cancellation::CancellationToken;
        let mut request = sample_request();
        request.scope_context.thread_id = Some("A".into());
        let read = TransitiveActionSubspaceSnapshot {
            operation: request.operation.clone(),
            subspace: "read".into(),
            direct_effects: vec![Effect::Read],
            children: vec![],
        };
        let mut solicit = read.clone();
        solicit.direct_effects.push(Effect::Solicit);
        let nested = TransitiveActionSubspaceSnapshot {
            children: vec![solicit],
            ..read.clone()
        };
        CancellationToken::new().with_async_scope(async |scope| {
            for (snapshot, expected) in [(None, false), (Some(read), true), (Some(nested), false)] {
                request.subspace_snapshot = snapshot;
                let context = RuleEvaluationContext::new(request.clone(), None, Timestamp::UNIX_EPOCH);
                for (source, expected) in [
                    ("$request | call read_only | is true", expected),
                    ("$request.read_only() | is true", expected),
                    ("$request.read_only | is true", expected),
                    ("request | call read_only", expected),
                    ("$request.effective_caller().origin() | is ExecutionOrigin::Agent", true),
                    ("$request.scope_context.thread_id | is $request.effective_caller().chat_id()", true),
                    ("$request.effective_caller().is_human() | is false", true),
                    ("$chat_access_granted | is false", true),
                    ("$request.chat_access_granted | is false", true),
                ] {
                    let expression = CloudTerrastodonShellExpression::parse_cached_rule_expression(source)?;
                    expression.validate_for_rule_evaluation()?;
                    let result = expression.invoke_in_rule_evaluation(&scope, &mut context.seed_variables()?, &context).await?;
                    assert_eq!(*result.peek_facet().unwrap().get::<bool>()?, expected, "{source}");
                }
            }
            eyre::Ok(())
        }).await
    }

    #[test]
    fn request_validation_checks_nested_fields_receivers_and_results_in_untaken_branches() {
        use crate::ShellRuleExpression;
        for condition in [
            "$request.scope_context.thread_typo | is unset",
            "echo hello | call read_only",
            "$temporary | call nonexistent",
            "$request.origin.read_only() | is true",
            "$request | call read_onyl | is true",
            "request | call read_onyl | is true",
            "$request.effective_caller().read_only()",
            "$request.effective_caller().origin() | is ExecutionOrigin::Agnet",
            "$request.operation | is $request.read_onyl()",
            "$request.read_only().nonexistent",
            "$request.read_only(true)",
        ] {
            let rule = format!("if {{ value false }} {{ if {{ {condition} }} {{ permit }} }}");
            assert!(rule.parse::<ShellRuleExpression>().is_err(), "{condition}");
        }
        assert!(
            "$request.canonical_arguments.value.an_open_field | is --missing"
                .parse::<ShellRuleExpression>()
                .is_ok()
        );
    }

    #[tokio::test]
    async fn request_paths_preserve_null_missing_and_authenticated_identity() -> Result<()> {
        use crate::CloudTerrastodonShellExpression;
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        use teamy_cancellation::CancellationToken;
        let mut req = sample_request();
        req.scope_context.thread_id = Some("A".into());
        req.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"chat_id":"A","empty":null}"#,
        )?);
        let ctx = RuleEvaluationContext::new(req, None, Timestamp::UNIX_EPOCH);
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let argument = CloudTerrastodonShellExpression::parse_cached_rule_expression(
                    "$request.canonical_arguments.value.chat_id",
                )?;
                let output = argument
                    .invoke_in_rule_evaluation(&scope, &mut ctx.seed_variables()?, &ctx)
                    .await?;
                assert_eq!(
                    output
                        .peek_facet()
                        .unwrap()
                        .get::<facet_value::Value>()?
                        .as_string()
                        .unwrap()
                        .as_str(),
                    "A"
                );
                for path in [
                    "arguments.empty | is --present",
                    "arguments.empty | is null",
                    "arguments.absent | is --missing",
                    "canonical_arguments.chat_id | is $request.caller.chat_id",
                    "arguments.chat_id | is $request.scope_context.thread_id",
                ] {
                    let expr = CloudTerrastodonShellExpression::parse_cached_rule_expression(
                        &format!("$request.{path}"),
                    )?;
                    expr.validate_for_rule_evaluation()?;
                    let result = expr
                        .invoke_in_rule_evaluation(&scope, &mut ctx.seed_variables()?, &ctx)
                        .await?;
                    assert!(*result.peek_facet().unwrap().get::<bool>()?, "{path}");
                }
                assert!(
                    crate::rule_request_path::RuleRequestPath::parse(
                        "$request.arguments.chat_id.malformed"
                    )?
                    .resolve(&ctx)
                    .is_err()
                );
                eyre::Ok(())
            })
            .await
    }
    #[tokio::test]
    async fn typed_rule_conditions_and_else_preserve_legacy_decisions() -> Result<()> {
        use crate::CloudTerrastodonShellExpression;
        use crate::ShellRuleExpression;
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        use teamy_cancellation::CancellationToken;
        let mut request = sample_request();
        request.canonical_arguments = Some(CanonicalOperationArguments::new(
            facet_value::value!({ "auth_source": "pat", "tenant": null }),
        ));
        let context = RuleEvaluationContext::new(request, None, Timestamp::UNIX_EPOCH);
        CancellationToken::new().with_async_scope(async |scope| {
            for condition in [
                "origin | is ExecutionOrigin::Agent",
                "origin | is not ExecutionOrigin::User",
                "origin | is agent",
                r#"origin | is '"agent"'"#,
                "arguments.tenant | is unset",
                "arguments.account | is unset",
                "arguments.auth_source | is PAT",
                "arguments.auth_source | is AuthSource::PersonalAccessToken",
                "canonical_arguments | select value.auth_source | is not azure-cli",
                r#"canonical_arguments | from json | select value.auth_source | is '"pat"'"#,
            ] {
                let source = format!("$request.{condition}");
                let expression = CloudTerrastodonShellExpression::parse_cached_rule_expression(&source)?;
                expression.validate_for_rule_evaluation()?;
                let result = expression.invoke_in_rule_evaluation(&scope, &mut context.seed_variables()?, &context).await?;
                assert!(*result.peek_facet().unwrap().get::<bool>()?, "{source}");
            }
            let mut definitions = Vec::new();
            for keyword in ["", "else"] {
                let source = format!(r#"if {{ $request.arguments.auth_source | is not pat }} {{ deny --reason "not a PAT" }} {keyword} {{ if {{ $request.origin | is Agent }} {{ deny --reason "literal }} else {{ ; λ" }} }}"#);
                let rule: ShellRuleExpression = source.parse()?;
                let formatted = rule.diagnostic_definition();
                assert!(formatted.contains("} else {\n    if "), "{formatted}");
                assert!(formatted.contains(r#""literal } else { ; λ""#));
                let expression = CloudTerrastodonShellExpression::parse_cached_rule_expression(&formatted)?;
                let evaluation = RuleEvaluationContext::new(context.request.clone(), None, Timestamp::UNIX_EPOCH);
                expression.invoke_in_rule_evaluation(&scope, &mut evaluation.seed_variables()?, &evaluation).await?;
                let Some(OperationAuthorizationDecision::Deny(denial)) = evaluation.decision()? else {
                    eyre::bail!("expected else branch for {formatted}");
                };
                assert_eq!(denial.reason, "literal } else { ; λ");
                definitions.push(formatted);
            }
            assert_eq!(definitions[0], definitions[1]);
            eyre::Ok(())
        }).await?;
        for invalid in [
            "$request.origin | is ExecutionOrigin::Agnet",
            "$request.origin | is AuthSource::Agent",
            "$request.origin | is >= ExecutionOrigin::User",
            "$request.arguments.auth_source | is not paat",
            "if { value true } { permit } else",
            "if { value true } { permit } else deny",
            "if { value true } { permit } else { az rg list }",
        ] {
            assert!(invalid.parse::<ShellRuleExpression>().is_err(), "{invalid}");
        }
        Ok(())
    }

    #[test]
    fn seeds_isolated_request_variable_and_allows_single_decision() -> Result<()> {
        let now = Timestamp::UNIX_EPOCH;
        let context = RuleEvaluationContext::new(sample_request(), Some("rule-1".to_owned()), now);

        let variables = context.seed_variables()?;
        let stored = variables
            .get("request")
            .unwrap()
            .peek_facet()
            .unwrap()
            .get::<cloud_terrastodon_execution::AuthorizationDecisionRequest>()?;
        assert_eq!(stored.operation(), "example::Operation");
        assert!(!context.has_decision());
        assert!(context.decision()?.is_none());

        let deny =
            OperationAuthorizationDecisionResponse::Deny(OperationAuthorizationDenyDetails {
                decided_at: now,
                operation: "example::Operation".to_owned(),
                reason: "blocked".to_owned(),
                scope: OperationAuthorizationScope::Global,
                rule_id: Some("rule-1".to_owned()),
                rule_definition: None,
            });
        context.emit_decision(deny.clone())?;
        assert!(context.has_decision());
        assert!(matches!(
            context.decision()?,
            Some(cloud_terrastodon_execution::OperationAuthorizationDecision::Deny(_))
        ));
        assert!(context.emit_decision(deny).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn unified_request_enum_supports_variant_is_common_dot_access_and_match() -> Result<()> {
        use crate::CloudTerrastodonShellExpression;
        use cloud_terrastodon_execution::AuthorizationDecisionRequest;
        use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
        use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
        use teamy_cancellation::CancellationToken;

        let read_snapshot = TransitiveActionSubspaceSnapshot {
            operation: "example::ReadOp".to_owned(),
            subspace: "read".to_owned(),
            direct_effects: vec![Effect::Read],
            children: vec![],
        };
        let mut exec_req = sample_request();
        exec_req.operation = "example::ReadOp".to_owned();
        exec_req.subspace_snapshot = Some(read_snapshot.clone());

        let disclosure_req =
            OperationExecutionResultDisclosureAuthorizationDecisionRequest::prepare_error(
                ExecutionOrigin::Agent,
                OperationAuthorizationScopeContext::default(),
                Some("example::ReadOp".to_owned()),
                Some(read_snapshot),
                Some("tutor shell --help".to_owned()),
                Some(42),
            );

        let exec_ctx = RuleEvaluationContext::new(
            AuthorizationDecisionRequest::execution(exec_req),
            Some("unified-rule".to_owned()),
            Timestamp::UNIX_EPOCH,
        );
        let disclosure_ctx = RuleEvaluationContext::new(
            AuthorizationDecisionRequest::result_disclosure(disclosure_req),
            Some("unified-rule".to_owned()),
            Timestamp::UNIX_EPOCH,
        );

        CancellationToken::new()
            .with_async_scope(async |scope| {
                for (source, exec_expected, disclosure_expected) in [
                    ("$request | is Execution", true, false),
                    ("$request | is ResultDisclosure", false, true),
                    ("$request | is AuthorizationDecisionRequest::Execution", true, false),
                    (
                        "$request | is AuthorizationDecisionRequest::ResultDisclosure",
                        false,
                        true,
                    ),
                    ("$request | is not Execution", false, true),
                    ("$request.origin | is ExecutionOrigin::Agent", true, true),
                    ("$request.operation | is '\"example::ReadOp\"'", true, true),
                    ("$request.operation | is example::ReadOp", true, true),
                    ("$request.operation | is other::ReadOp", false, false),
                    ("$request.read_only() | is true", true, true),
                    ("$request.is_result_disclosure() | is true", false, true),
                ] {
                    let expr =
                        CloudTerrastodonShellExpression::parse_cached_rule_expression(source)?;
                    expr.validate_for_rule_evaluation()?;
                    let exec_out = expr
                        .invoke_in_rule_evaluation(&scope, &mut exec_ctx.seed_variables()?, &exec_ctx)
                        .await?;
                    assert_eq!(
                        *exec_out.peek_facet().unwrap().get::<bool>()?,
                        exec_expected,
                        "exec: {source}"
                    );
                    let disc_out = expr
                        .invoke_in_rule_evaluation(
                            &scope,
                            &mut disclosure_ctx.seed_variables()?,
                            &disclosure_ctx,
                        )
                        .await?;
                    assert_eq!(
                        *disc_out.peek_facet().unwrap().get::<bool>()?,
                        disclosure_expected,
                        "disclosure: {source}"
                    );
                }

                // Variant-only fields cannot be accessed on the unnarrowed union.
                assert!(
                    "$request.outcome_kind | is PrepareError"
                        .parse::<crate::ShellRuleExpression>()
                        .is_err()
                );

                // Narrowing via `match ResultDisclosure { ... }` accesses `outcome_kind` and permits!
                let match_rule = r#"if { $request.read_only() | is true } { $request | match ResultDisclosure { if { $variant.outcome_kind | is ResultDisclosureOutcomeKind::PrepareError } { permit } } }"#;
                let expr =
                    CloudTerrastodonShellExpression::parse_cached_rule_expression(match_rule)?;
                expr.validate_for_rule_evaluation()?;
                let disc_only = RuleEvaluationContext::new(
                    disclosure_ctx.request.clone(),
                    Some("match-rule".to_owned()),
                    Timestamp::UNIX_EPOCH,
                );
                expr.invoke_in_rule_evaluation(&scope, &mut disc_only.seed_variables()?, &disc_only)
                    .await?;
                assert!(matches!(
                    disc_only.decision()?,
                    Some(OperationAuthorizationDecision::Permit(_))
                ));
                assert_eq!(
                    disclosure_ctx
                        .request
                        .as_result_disclosure()
                        .unwrap()
                        .outcome_kind,
                    ResultDisclosureOutcomeKind::PrepareError
                );

                // The same rule does NOT permit Execution because `match ResultDisclosure` doesn't match!
                let exec_only = RuleEvaluationContext::new(
                    exec_ctx.request.clone(),
                    Some("match-rule".to_owned()),
                    Timestamp::UNIX_EPOCH,
                );
                expr.invoke_in_rule_evaluation(&scope, &mut exec_only.seed_variables()?, &exec_only)
                    .await?;
                assert!(exec_only.decision()?.is_none());
                eyre::Ok(())
            })
            .await
    }
}
