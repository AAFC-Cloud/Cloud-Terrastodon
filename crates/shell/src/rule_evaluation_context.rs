use crate::ShellVariables;
use crate::shell_variable_reference::ShellVariableReference;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::OperationAuthorizationAskDetails;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_value::VArray;
use facet_value::VObject;
use facet_value::Value;
use facet_value::to_value;
use jiff::Timestamp;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

/// Execution state for evaluating a single authorization rule inside the
/// isolated rule-evaluation subshell.
#[derive(Debug, Clone)]
pub struct RuleEvaluationContext {
    /// Candidate invocation metadata being inspected by the active rule.
    pub request: OperationAuthorizationDecisionRequest,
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
        request: OperationAuthorizationDecisionRequest,
        rule_id: Option<String>,
        now: Timestamp,
    ) -> Self {
        Self {
            request,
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
    pub(crate) fn selectors(path: &str) -> Result<Vec<&str>> {
        let reference =
            ShellVariableReference::parse(path)?.ok_or_else(|| eyre!("Expected a request path"))?;
        ensure!(
            reference.name == "request" && !reference.selectors.is_empty(),
            "Expected a request path"
        );
        Self::validate_path(&reference.selectors)?;
        Ok(reference.selectors)
    }
    pub(crate) fn validate_path(path: &[&str]) -> Result<()> {
        ensure!(
            matches!(
                path.first().copied(),
                Some(
                    "arguments"
                        | "canonical_arguments"
                        | "caller"
                        | "scope_context"
                        | "pipeline_input"
                        | "resources"
                        | "origin"
                        | "operation"
                        | "argument_shapes"
                        | "argument_provenance"
                        | "presented_arguments"
                        | "subspace_snapshot"
                        | "read_only"
                        | "account_selectors"
                        | "tenant_selectors"
                        | "parent_permit"
                        | "chat_access_granted"
                )
            ),
            "Unknown request field"
        );
        Ok(())
    }
    /// A simulation has only the literal selector. During live review include
    /// equivalent names supplied by canonicalization for this exact field.
    fn identity_selectors(&self, name: &str) -> Value {
        let mut selectors = Vec::new();
        if let Some(canonical) = self
            .request
            .canonical_arguments
            .as_ref()
            .and_then(|args| args.as_value().as_object())
            .and_then(|fields| fields.get(name))
            .and_then(Value::as_string)
        {
            selectors.push(canonical.as_str());
            if let Some(slot) = self
                .request
                .presented_arguments
                .as_ref()
                .and_then(|args| args.slot(&[name]))
                && slot.canonical_value == canonical.as_str()
            {
                selectors.extend(
                    slot.choices
                        .iter()
                        .filter(|c| !c.is_canonical)
                        .map(|c| c.value.as_str()),
                );
            }
        }
        Value::from(selectors.into_iter().map(Value::from).collect::<VArray>())
    }

    pub(crate) fn resolve(&self, path: &[&str]) -> Result<Option<Value>> {
        let Some((&field, tail)) = path.split_first() else {
            return Ok(None);
        };
        let request = &self.request;
        if path == ["caller", "chat_id"] {
            return Ok(request.effective_caller().chat_id().map(Value::from));
        }
        let mut value = match field {
            "chat_access_granted" => Value::from(self.has_chat_access()),
            "account_selectors" => self.identity_selectors("account"),
            "tenant_selectors" => self.identity_selectors("tenant"),
            "read_only" => Value::from(
                request
                    .subspace_snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.is_read_only()),
            ),
            // Keep the original { value: ... } wrapper for exact permits and
            // legacy rules. $request.arguments directly exposes its inner value.
            "canonical_arguments" if tail.is_empty() || tail[0] == "value" => {
                if let Some(args) = &request.canonical_arguments {
                    let mut fields = VObject::new();
                    fields.insert("value", args.as_value().clone());
                    Value::from(fields)
                } else {
                    Value::NULL
                }
            }
            "arguments" | "canonical_arguments" => {
                let Some(args) = &request.canonical_arguments else {
                    return Ok(None);
                };
                args.as_value().clone()
            }
            "origin" => Value::from(request.origin.to_string()),
            "argument_shapes" => Value::from(
                request
                    .argument_shapes
                    .iter()
                    .map(|name| Value::from(name.as_str()))
                    .collect::<VArray>(),
            ),
            "scope_context" => to_value(&request.scope_context)?,
            "operation" => Value::from(request.operation.as_str()),
            "caller" => to_value(&request.effective_caller())?,
            "argument_provenance" => to_value(&request.argument_provenance)?,
            "pipeline_input" => to_value(&request.pipeline_input)?,
            "resources" => to_value(&request.resources)?,
            "presented_arguments" => to_value(&request.presented_arguments)?,
            "subspace_snapshot" => to_value(&request.subspace_snapshot)?,
            "parent_permit" => to_value(&request.parent_permit)?,
            _ => {
                eyre::bail!("Unknown request field {field:?}");
            }
        };
        for key in tail {
            let next = if let Some(o) = value.as_object() {
                o.get(key)
            } else if let Some(a) = value.as_array() {
                a.get(key.parse::<usize>()?)
            } else if value.is_null() {
                return Ok(None);
            } else {
                eyre::bail!("Cannot descend through scalar at {key}");
            };
            let Some(next) = next else { return Ok(None) };
            value = next.clone()
        }
        Ok(Some(value))
    }
    /// Create an isolated variable workspace seeded with `$request`.
    pub fn seed_variables(&self) -> Result<ShellVariables> {
        let mut variables = ShellVariables::default();
        variables.set("request", CliOutput::facet(self.request.clone()))?;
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
                assert!(ctx.resolve(&["arguments", "chat_id", "malformed"]).is_err());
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
            .get::<OperationAuthorizationDecisionRequest>()?;
        assert_eq!(stored.operation, "example::Operation");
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
}
