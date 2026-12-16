use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::sync::Arc;
use std::sync::Mutex;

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
    decision: Arc<Mutex<Option<OperationAuthorizationDecisionResponse>>>,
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
            decision: Arc::new(Mutex::new(None)),
        }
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
    pub fn decision(&self) -> Result<Option<OperationAuthorizationDecisionResponse>> {
        let guard = self
            .decision
            .lock()
            .map_err(|_| eyre!("rule evaluation decision lock was poisoned"))?;
        Ok(guard.clone())
    }

    /// Return whether a decision has already been emitted during this rule run.
    pub fn has_decision(&self) -> bool {
        self.decision
            .lock()
            .is_ok_and(|guard| guard.is_some())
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

    #[test]
    fn seeds_isolated_request_variable_and_allows_single_decision() -> Result<()> {
        let now = Timestamp::UNIX_EPOCH;
        let context = RuleEvaluationContext::new(
            sample_request(),
            Some("rule-1".to_owned()),
            now,
        );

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

        let deny = OperationAuthorizationDecisionResponse::Deny(
            OperationAuthorizationDenyDetails {
                decided_at: now,
                operation: "example::Operation".to_owned(),
                reason: "blocked".to_owned(),
                scope: OperationAuthorizationScope::Global,
                rule_id: Some("rule-1".to_owned()),
            },
        );
        context.emit_decision(deny.clone())?;
        assert!(context.has_decision());
        assert_eq!(context.decision()?, Some(deny.clone()));
        assert!(context.emit_decision(deny).is_err());
        Ok(())
    }
}
