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
use facet_value::Value;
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
    fn identity_selectors(&self, name: &str) -> Result<Value> {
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
        Ok(facet_json::from_str(&facet_json::to_string(&selectors)?)?)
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
            "account_selectors" => self.identity_selectors("account")?,
            "tenant_selectors" => self.identity_selectors("tenant")?,
            "read_only" => Value::from(
                request
                    .subspace_snapshot
                    .as_ref()
                    .is_some_and(|snapshot| snapshot.is_read_only()),
            ),
            "arguments" | "canonical_arguments"
                if field == "arguments" || (!tail.is_empty() && tail[0] != "value") =>
            {
                let Some(args) = &request.canonical_arguments else {
                    return Ok(None);
                };
                args.as_value().clone()
            }
            "origin" => facet_json::from_str(&facet_json::to_string(&request.origin)?)?,
            "scope_context" => {
                facet_json::from_str(&facet_json::to_string(&request.scope_context)?)?
            }
            "operation" => Value::from(request.operation.as_str()),
            "caller" => facet_json::from_str(&facet_json::to_string(&request.effective_caller())?)?,
            _ => {
                let root: Value = facet_json::from_str(&facet_json::to_string(request)?)?;
                let Some(v) = root.as_object().and_then(|o| o.get(field)) else {
                    return Ok(None);
                };
                v.clone()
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
