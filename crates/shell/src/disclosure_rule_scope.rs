use crate::ShellRuleExpression;
use crate::rule_operand::RuleOperand;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;

/// Scope for saving a result-disclosure rule directly from a disclosure review.
///
/// Only scopes consistent with the reviewed disclosure requests are admissible,
/// and the generated action always matches the reviewer's share/withhold choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
#[facet(rename_all = "kebab-case")]
pub enum DisclosureRuleScope {
    /// Apply to any command whose preparation or argument parsing failed.
    PrepareErrors,
    /// Apply to prepare or parse failures whose statically resolved command is read-only.
    ReadOnlyPrepareErrors,
    /// Apply to prepare or parse failures for the single resolved operation in this review.
    OperationPrepareErrors,
    /// Apply to all outputs and diagnostics of read-only commands.
    ReadOnlyResults,
    /// Apply to all outputs and diagnostics of the single resolved operation in this review.
    OperationResults,
    /// The decision and message for a blocked command. Rule source is excluded.
    PolicyDenials,
}

impl DisclosureRuleScope {
    /// Default denial reason when a reviewer withholds results via a saved rule without custom text.
    pub const DEFAULT_DENY_REASON: &str = "Withheld by saved disclosure rule";

    /// Canonical template rule for automatically sharing parse and prepare errors with the model.
    pub fn share_prepare_errors_expression() -> Result<ShellRuleExpression> {
        r#"$request | match ResultDisclosure { if { $variant.outcome_kind | is ResultDisclosureOutcomeKind::PrepareError } { permit } }"#
            .parse()
    }

    /// Canonical template rule for automatically sharing results of read-only commands with the model.
    pub fn share_read_only_results_expression() -> Result<ShellRuleExpression> {
        r#"if { $request | is ResultDisclosure } { if { $request.read_only() | is true } { permit } }"#
            .parse()
    }

    /// Return the shared resolved operation name when every request is a non-hidden
    /// disclosure request for the exact same resolved command.
    pub fn single_resolved_operation(requests: &[AuthorizationDecisionRequest]) -> Option<&str> {
        if requests.is_empty() {
            return None;
        }
        let mut resolved = None;
        for request in requests {
            let disclosure = request.as_result_disclosure()?;
            if disclosure.has_hidden_inputs() {
                return None;
            }
            let operation = disclosure.resolved_operation.as_deref()?;
            match resolved {
                None => resolved = Some(operation),
                Some(existing) if existing == operation => {}
                Some(_) => return None,
            }
        }
        resolved
    }

    /// Return all rule scopes valid for the reviewed disclosure requests in display order.
    pub fn applicable(requests: &[AuthorizationDecisionRequest]) -> Vec<Self> {
        let Some(disclosures) = Self::non_hidden_disclosures(requests) else {
            return Vec::new();
        };
        let all_prepare_error = disclosures
            .iter()
            .all(|req| req.outcome_kind == ResultDisclosureOutcomeKind::PrepareError);
        let all_read_only = disclosures.iter().all(|req| req.read_only());
        let has_single_operation = Self::single_resolved_operation(requests).is_some();

        let mut scopes = Vec::with_capacity(5);
        if disclosures
            .iter()
            .all(|req| req.outcome_kind == ResultDisclosureOutcomeKind::PolicyDenied)
        {
            scopes.push(Self::PolicyDenials);
        }
        if all_prepare_error {
            scopes.push(Self::PrepareErrors);
            if all_read_only {
                scopes.push(Self::ReadOnlyPrepareErrors);
            }
            if has_single_operation {
                scopes.push(Self::OperationPrepareErrors);
            }
        }
        if all_read_only {
            scopes.push(Self::ReadOnlyResults);
        }
        if has_single_operation {
            scopes.push(Self::OperationResults);
        }
        scopes
    }

    /// Short display segment for a canonical operation path.
    pub fn short_operation(operation: &str) -> &str {
        operation.rsplit("::").next().unwrap_or(operation)
    }

    /// Concise UI chip label for this rule scope.
    pub fn chip_label(self, operation: Option<&str>) -> String {
        match self {
            Self::PrepareErrors => "All prepare errors".to_owned(),
            Self::PolicyDenials => "All execution denials".to_owned(),
            Self::ReadOnlyPrepareErrors => "Read-only prepare errors".to_owned(),
            Self::OperationPrepareErrors => format!(
                "Prepare errors · {}",
                operation.map(Self::short_operation).unwrap_or("command")
            ),
            Self::ReadOnlyResults => "All read-only results".to_owned(),
            Self::OperationResults => format!(
                "All results · {}",
                operation.map(Self::short_operation).unwrap_or("command")
            ),
        }
    }

    /// Explanatory tooltip describing the rule this scope will save on submit.
    pub fn tooltip(self, share: bool, operation: Option<&str>) -> String {
        let verb = if share { "share" } else { "withhold" };
        let preposition = if share { "with" } else { "from" };
        match self {
            Self::PolicyDenials => format!(
                "{verb} denial messages {preposition} the model. Rule source requires separate approval."
            ),
            Self::PrepareErrors => {
                format!("Always {verb} parse and prepare diagnostics {preposition} the model")
            }
            Self::ReadOnlyPrepareErrors => format!(
                "Always {verb} parse and prepare diagnostics of read-only commands {preposition} the model"
            ),
            Self::OperationPrepareErrors => format!(
                "Always {verb} parse and prepare diagnostics of {} {preposition} the model",
                operation.unwrap_or("this operation")
            ),
            Self::ReadOnlyResults => format!(
                "Always {verb} outputs and diagnostics of read-only commands {preposition} the model"
            ),
            Self::OperationResults => format!(
                "Always {verb} outputs and diagnostics of {} {preposition} the model",
                operation.unwrap_or("this operation")
            ),
        }
    }

    /// Build the validated `ct` shell rule expression for this scope and reviewer choice.
    pub fn expression(
        self,
        requests: &[AuthorizationDecisionRequest],
        share: bool,
        reason: Option<&str>,
    ) -> Result<ShellRuleExpression> {
        self.expression_with_terms(requests, share, reason, None, None)
    }

    /// Optional argument constraints apply to one reviewed operation. An empty
    /// field slice means exact canonical arguments, including the set of keys.
    pub fn expression_with_terms(
        self,
        requests: &[AuthorizationDecisionRequest],
        share: bool,
        reason: Option<&str>,
        until: Option<Timestamp>,
        fields: Option<&[String]>,
    ) -> Result<ShellRuleExpression> {
        ensure!(
            fields.is_none() || (self == Self::OperationResults && requests.len() == 1),
            "Argument matching requires a single operation result"
        );
        ensure!(
            !requests.is_empty(),
            "No disclosure requests to build a rule from"
        );
        let disclosures = requests
            .iter()
            .map(|request| {
                request.as_result_disclosure().ok_or_else(|| {
                    eyre!("Disclosure rule scopes require ResultDisclosure requests")
                })
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            !disclosures.iter().any(|req| req.has_hidden_inputs()),
            "Cannot save a disclosure rule for requests containing hidden content"
        );
        ensure!(
            !share || reason.is_none_or(|text| text.trim().is_empty()),
            "A denial reason cannot accompany a share rule"
        );

        let action = if share {
            until.map_or_else(
                || "permit".to_owned(),
                |end| format!("permit --until {end}"),
            )
        } else {
            let normalized = reason
                .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| Self::DEFAULT_DENY_REASON.to_owned());
            let denial = if normalized.starts_with('-') {
                let flag = ShellTokenStream::quote_argument(&format!("--reason={normalized}"));
                format!("deny {flag}")
            } else {
                let quoted = ShellTokenStream::quote_argument(&normalized);
                format!("deny --reason {quoted}")
            };
            match until {
                Some(end) => format!("{denial} --until {end}"),
                None => denial,
            }
        };

        let all_prepare_error = disclosures
            .iter()
            .all(|req| req.outcome_kind == ResultDisclosureOutcomeKind::PrepareError);
        let all_read_only = disclosures.iter().all(|req| req.read_only());

        match self {
            Self::PolicyDenials => {
                ensure!(
                    disclosures
                        .iter()
                        .all(|req| req.outcome_kind == ResultDisclosureOutcomeKind::PolicyDenied),
                    "Only blocked commands support this scope"
                );
                format!("$request | match ResultDisclosure {{ if {{ $variant.outcome_kind | is ResultDisclosureOutcomeKind::PolicyDenied }} {{ {action} }} }}").parse()
            }
            Self::PrepareErrors => {
                ensure!(
                    all_prepare_error,
                    "Prepare-error rule scope requires a prepare or parse rejection"
                );
                if share && until.is_none() {
                    return Self::share_prepare_errors_expression();
                }
                format!(
                    r#"$request | match ResultDisclosure {{ if {{ $variant.outcome_kind | is ResultDisclosureOutcomeKind::PrepareError }} {{ {action} }} }}"#
                )
                .parse()
            }
            Self::ReadOnlyPrepareErrors => {
                ensure!(
                    all_prepare_error,
                    "Prepare-error rule scope requires a prepare or parse rejection"
                );
                ensure!(
                    all_read_only,
                    "Read-only rule scope requires read-only commands"
                );
                format!(
                    r#"if {{ $request.read_only() | is true }} {{ $request | match ResultDisclosure {{ if {{ $variant.outcome_kind | is ResultDisclosureOutcomeKind::PrepareError }} {{ {action} }} }} }}"#
                )
                .parse()
            }
            Self::OperationPrepareErrors => {
                ensure!(
                    all_prepare_error,
                    "Prepare-error rule scope requires a prepare or parse rejection"
                );
                let operation = Self::single_resolved_operation(requests).ok_or_else(|| {
                    eyre!("Operation rule scope requires a single resolved command")
                })?;
                let op_arg = RuleOperand::operation_argument(operation)?;
                format!(
                    r#"if {{ $request.operation | is {op_arg} }} {{ $request | match ResultDisclosure {{ if {{ $variant.outcome_kind | is ResultDisclosureOutcomeKind::PrepareError }} {{ {action} }} }} }}"#
                )
                .parse()
            }
            Self::ReadOnlyResults => {
                ensure!(
                    all_read_only,
                    "Read-only rule scope requires read-only commands"
                );
                if share && until.is_none() {
                    return Self::share_read_only_results_expression();
                }
                format!(
                    r#"if {{ $request | is ResultDisclosure }} {{ if {{ $request.read_only() | is true }} {{ {action} }} }}"#
                )
                .parse()
            }
            Self::OperationResults => {
                let mut action = action;
                if let Some(fields) = fields {
                    let request = disclosures[0].to_operation_request();
                    if fields.is_empty() {
                        let args = request
                            .canonical_arguments
                            .as_ref()
                            .ok_or_else(|| eyre!("Missing canonical arguments"))?;
                        let expected =
                            ShellTokenStream::quote_argument(&facet_json::to_string(args)?);
                        action = format!(
                            "if {{ $request.canonical_arguments | is {expected} }} {{ {action} }}"
                        );
                    } else {
                        OperationAuthorizationArgumentMatch::selected_fields(&request, fields)?;
                        let values = ShellRuleExpression::denial_arguments(&request)?;
                        for name in fields.iter().rev() {
                            let value = values
                                .get(name)
                                .ok_or_else(|| eyre!("Unavailable argument {name}"))?;
                            let arg = ShellTokenStream::quote_argument(value);
                            action = format!(
                                "if {{ $request.canonical_arguments.value.{name} | is {arg} }} {{ {action} }}"
                            );
                        }
                    }
                }
                let operation = Self::single_resolved_operation(requests).ok_or_else(|| {
                    eyre!("Operation rule scope requires a single resolved command")
                })?;
                let op_arg = RuleOperand::operation_argument(operation)?;
                format!(
                    r#"if {{ $request | is ResultDisclosure }} {{ if {{ $request.operation | is {op_arg} }} {{ {action} }} }}"#
                )
                .parse()
            }
        }
    }

    fn non_hidden_disclosures(
        requests: &[AuthorizationDecisionRequest],
    ) -> Option<Vec<&OperationExecutionResultDisclosureAuthorizationDecisionRequest>> {
        if requests.is_empty() {
            return None;
        }
        let mut disclosures = Vec::with_capacity(requests.len());
        for request in requests {
            let disclosure = request.as_result_disclosure()?;
            if disclosure.has_hidden_inputs() {
                return None;
            }
            disclosures.push(disclosure);
        }
        Some(disclosures)
    }
}

cloud_terrastodon_registry::register_thing!(DisclosureRuleScope);

#[cfg(test)]
mod tests {
    use super::DisclosureRuleScope;
    use crate::AgentApprovalPolicy;
    use crate::AgentApprovalRule;
    use crate::ShellRuleExpression;
    use cloud_terrastodon_execution::AuthorizationDecisionRequest;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecision;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use eyre::Result;
    use jiff::Timestamp;
    use teamy_cancellation::CancellationToken;

    fn snapshot(operation: &str, effects: Vec<Effect>) -> TransitiveActionSubspaceSnapshot {
        TransitiveActionSubspaceSnapshot {
            operation: operation.to_owned(),
            subspace: "default".to_owned(),
            direct_effects: effects,
            children: Vec::new(),
        }
    }

    fn prepare_error(
        operation: Option<&str>,
        effects: Option<Vec<Effect>>,
    ) -> AuthorizationDecisionRequest {
        let resolved = operation.map(str::to_owned);
        let subspace = operation
            .zip(effects)
            .map(|(op, effects)| snapshot(op, effects));
        AuthorizationDecisionRequest::result_disclosure(
            OperationExecutionResultDisclosureAuthorizationDecisionRequest::prepare_error(
                ExecutionOrigin::Agent,
                OperationAuthorizationScopeContext::default(),
                resolved,
                subspace,
                Some("help shell | head -50".to_owned()),
                Some(24),
            ),
        )
    }

    fn output_request(
        operation: &str,
        effects: Vec<Effect>,
        hidden_content: bool,
    ) -> AuthorizationDecisionRequest {
        let exec = OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: operation.to_owned(),
            argument_shapes: vec![operation.to_owned()],
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: Some(snapshot(operation, effects)),
            origin: ExecutionOrigin::Agent,
            scope_context: OperationAuthorizationScopeContext::default(),
            parent_permit: None,
        };
        AuthorizationDecisionRequest::result_disclosure(
            OperationExecutionResultDisclosureAuthorizationDecisionRequest::from_execution_request(
                exec,
                ResultDisclosureOutcomeKind::Output,
                Some("help shell".to_owned()),
                1,
                hidden_content,
                Some(12),
            ),
        )
    }

    fn execution_request(operation: &str, effects: Vec<Effect>) -> AuthorizationDecisionRequest {
        AuthorizationDecisionRequest::execution(OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: operation.to_owned(),
            argument_shapes: vec![operation.to_owned()],
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: Some(snapshot(operation, effects)),
            origin: ExecutionOrigin::Agent,
            scope_context: OperationAuthorizationScopeContext::default(),
            parent_permit: None,
        })
    }

    #[test]
    fn applicable_filters_by_outcome_effects_operation_and_hidden_content() {
        let read_prepare = prepare_error(Some("example::HelpCommand"), Some(vec![Effect::Read]));
        assert_eq!(
            DisclosureRuleScope::applicable(&[read_prepare]),
            vec![
                DisclosureRuleScope::PrepareErrors,
                DisclosureRuleScope::ReadOnlyPrepareErrors,
                DisclosureRuleScope::OperationPrepareErrors,
                DisclosureRuleScope::ReadOnlyResults,
                DisclosureRuleScope::OperationResults,
            ]
        );

        let unresolved_prepare = prepare_error(None, None);
        assert_eq!(
            DisclosureRuleScope::applicable(std::slice::from_ref(&unresolved_prepare)),
            vec![DisclosureRuleScope::PrepareErrors]
        );
        assert!(
            DisclosureRuleScope::ReadOnlyPrepareErrors
                .expression(std::slice::from_ref(&unresolved_prepare), true, None)
                .is_err()
        );
        assert!(
            DisclosureRuleScope::OperationPrepareErrors
                .expression(&[unresolved_prepare], true, None)
                .is_err()
        );

        let write_prepare =
            prepare_error(Some("example::DeleteCommand"), Some(vec![Effect::Write]));
        assert_eq!(
            DisclosureRuleScope::applicable(&[write_prepare]),
            vec![
                DisclosureRuleScope::PrepareErrors,
                DisclosureRuleScope::OperationPrepareErrors,
                DisclosureRuleScope::OperationResults,
            ]
        );

        let read_output = output_request("example::HelpCommand", vec![Effect::Read], false);
        assert_eq!(
            DisclosureRuleScope::applicable(std::slice::from_ref(&read_output)),
            vec![
                DisclosureRuleScope::ReadOnlyResults,
                DisclosureRuleScope::OperationResults,
            ]
        );

        let second_read = output_request("example::LimitCommand", vec![Effect::Read], false);
        assert_eq!(
            DisclosureRuleScope::applicable(&[read_output, second_read]),
            vec![DisclosureRuleScope::ReadOnlyResults]
        );

        let hidden = output_request("example::HelpCommand", vec![Effect::Read], true);
        assert!(DisclosureRuleScope::applicable(std::slice::from_ref(&hidden)).is_empty());
        assert!(
            DisclosureRuleScope::ReadOnlyResults
                .expression(&[hidden], true, None)
                .is_err()
        );

        let exec = execution_request("example::HelpCommand", vec![Effect::Read]);
        assert!(DisclosureRuleScope::applicable(std::slice::from_ref(&exec)).is_empty());
        assert!(
            DisclosureRuleScope::ReadOnlyResults
                .expression(&[exec], true, None)
                .is_err()
        );
    }

    #[tokio::test]
    async fn timed_disclosure_checks_arguments_and_abstains_at_expiry() -> Result<()> {
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        let mut request = output_request("example::List", vec![Effect::Read], false);
        let AuthorizationDecisionRequest::ResultDisclosure(result) = &mut request else {
            unreachable!()
        };
        result.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"tenant":"a","limit":1}"#,
        )?);
        let end = Timestamp::from_second(60)?;
        for fields in [vec![], vec!["tenant".to_string()]] {
            let rule = DisclosureRuleScope::OperationResults.expression_with_terms(
                std::slice::from_ref(&request),
                true,
                None,
                Some(end),
                Some(&fields),
            )?;
            let engine = AgentApprovalPolicy::default()
                .with_proposed_rule(rule)?
                .shell_rule_engine()?;
            CancellationToken::new()
                .with_async_scope(async |scope| {
                    for (now, tenant, limit, expected) in [
                        (Timestamp::UNIX_EPOCH, "a", 1, true),
                        (Timestamp::UNIX_EPOCH, "b", 1, false),
                        (Timestamp::UNIX_EPOCH, "a", 2, !fields.is_empty()),
                        (end, "a", 1, false),
                    ] {
                        let mut current = request.clone();
                        let AuthorizationDecisionRequest::ResultDisclosure(result) = &mut current
                        else {
                            unreachable!()
                        };
                        result.canonical_arguments =
                            Some(CanonicalOperationArguments::from_json_str(&format!(
                                r#"{{"tenant":"{tenant}","limit":{limit}}}"#
                            ))?);
                        let decision = engine.evaluate_rules(&current, now, &scope).await?;
                        assert_eq!(
                            matches!(decision, OperationAuthorizationDecision::Permit(_)),
                            expected,
                            "{decision:?}"
                        );
                    }
                    eyre::Ok(())
                })
                .await?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn generated_rules_evaluate_disclosure_without_permitting_execution() -> Result<()> {
        let read_prepare = prepare_error(Some("example::HelpCommand"), Some(vec![Effect::Read]));
        let unresolved_prepare = prepare_error(None, None);
        let write_prepare =
            prepare_error(Some("example::DeleteCommand"), Some(vec![Effect::Write]));
        let read_output = output_request("example::HelpCommand", vec![Effect::Read], false);
        let other_output = output_request("example::OtherCommand", vec![Effect::Read], false);
        let mut execution_error = read_output.clone();
        let AuthorizationDecisionRequest::ResultDisclosure(disclosure) = &mut execution_error
        else {
            unreachable!("output_request always makes a disclosure request");
        };
        disclosure.outcome_kind = ResultDisclosureOutcomeKind::ExecutionError;
        let exec = execution_request("example::HelpCommand", vec![Effect::Read]);

        let eval = |rule: &crate::ShellRuleExpression,
                    request: &AuthorizationDecisionRequest|
         -> Result<AgentApprovalRule> {
            let policy = AgentApprovalPolicy::default().with_proposed_rule(rule.clone())?;
            policy.disclosure_requests_with_history(&[(request.clone(), false)], None)
        };

        // PrepareErrors (share): permits both resolved and unresolved prepare errors, not outputs or execution.
        let share_prepare = DisclosureRuleScope::PrepareErrors.expression(
            std::slice::from_ref(&read_prepare),
            true,
            None,
        )?;
        assert_eq!(
            share_prepare,
            DisclosureRuleScope::share_prepare_errors_expression()?
        );
        assert_eq!(
            eval(&share_prepare, &read_prepare)?,
            AgentApprovalRule::Allow
        );
        assert_eq!(
            eval(&share_prepare, &unresolved_prepare)?,
            AgentApprovalRule::Allow
        );
        assert_eq!(
            eval(&share_prepare, &write_prepare)?,
            AgentApprovalRule::Allow
        );
        assert_eq!(eval(&share_prepare, &read_output)?, AgentApprovalRule::Ask);
        assert_eq!(
            eval(&share_prepare, &execution_error)?,
            AgentApprovalRule::Ask
        );
        assert!(
            share_prepare
                .diagnostic_definition()
                .contains("ResultDisclosureOutcomeKind::PrepareError")
        );
        // Saved rules using the prior JSON spelling are still supported.
        let legacy: ShellRuleExpression = r#"$request | match ResultDisclosure { if { $variant.outcome_kind | is '"prepare-error"' } { permit } }"#.parse()?;
        assert_eq!(eval(&legacy, &read_prepare)?, AgentApprovalRule::Allow);
        assert_eq!(eval(&legacy, &read_output)?, AgentApprovalRule::Ask);

        // PrepareErrors (withhold with multiline, quotes, and leading dash): denies prepare errors cleanly.
        for (raw_reason, expected_reason) in [
            ("  don't \"leak\"\n details  ", "don't \"leak\" details"),
            ("-flag-like reason", "-flag-like reason"),
            ("   ", DisclosureRuleScope::DEFAULT_DENY_REASON),
        ] {
            let deny_prepare = DisclosureRuleScope::PrepareErrors.expression(
                std::slice::from_ref(&unresolved_prepare),
                false,
                Some(raw_reason),
            )?;
            let engine = AgentApprovalPolicy::default()
                .with_proposed_rule(deny_prepare)?
                .shell_rule_engine()?;
            CancellationToken::new()
                .with_async_scope(async |scope| {
                    let decision = engine
                        .evaluate_rules(&unresolved_prepare, Timestamp::UNIX_EPOCH, &scope)
                        .await?;
                    let OperationAuthorizationDecision::Deny(details) = decision else {
                        eyre::bail!("Expected deny for {raw_reason:?}, got {decision:?}");
                    };
                    assert_eq!(details.reason, expected_reason);
                    let exec_decision = engine
                        .evaluate_rules(&exec, Timestamp::UNIX_EPOCH, &scope)
                        .await?;
                    assert!(matches!(
                        exec_decision,
                        OperationAuthorizationDecision::Abstain
                    ));
                    eyre::Ok(())
                })
                .await?;
        }

        // ReadOnlyPrepareErrors: permits only read-only prepare errors.
        let ro_prepare = DisclosureRuleScope::ReadOnlyPrepareErrors.expression(
            std::slice::from_ref(&read_prepare),
            true,
            None,
        )?;
        assert_eq!(eval(&ro_prepare, &read_prepare)?, AgentApprovalRule::Allow);
        assert_eq!(
            eval(&ro_prepare, &unresolved_prepare)?,
            AgentApprovalRule::Ask
        );
        assert_eq!(eval(&ro_prepare, &write_prepare)?, AgentApprovalRule::Ask);
        assert_eq!(eval(&ro_prepare, &read_output)?, AgentApprovalRule::Ask);

        // OperationPrepareErrors: permits only matching operation's prepare errors.
        let op_prepare = DisclosureRuleScope::OperationPrepareErrors.expression(
            std::slice::from_ref(&read_prepare),
            true,
            None,
        )?;
        assert_eq!(eval(&op_prepare, &read_prepare)?, AgentApprovalRule::Allow);
        assert_eq!(eval(&op_prepare, &write_prepare)?, AgentApprovalRule::Ask);
        assert_eq!(eval(&op_prepare, &read_output)?, AgentApprovalRule::Ask);

        // ReadOnlyResults: matches read-only outputs and read-only prepare errors, never execution.
        let ro_results = DisclosureRuleScope::ReadOnlyResults.expression(
            std::slice::from_ref(&read_output),
            true,
            None,
        )?;
        assert_eq!(
            ro_results,
            DisclosureRuleScope::share_read_only_results_expression()?
        );
        assert_eq!(eval(&ro_results, &read_output)?, AgentApprovalRule::Allow);
        assert_eq!(eval(&ro_results, &read_prepare)?, AgentApprovalRule::Allow);
        assert_eq!(eval(&ro_results, &write_prepare)?, AgentApprovalRule::Ask);

        // OperationResults: matches only the selected operation's outputs and prepare errors.
        let op_results = DisclosureRuleScope::OperationResults.expression(
            std::slice::from_ref(&read_output),
            true,
            None,
        )?;
        assert!(
            op_results
                .diagnostic_definition()
                .contains("$request.operation | is example::HelpCommand")
        );
        assert_eq!(eval(&op_results, &read_output)?, AgentApprovalRule::Allow);
        assert_eq!(eval(&op_results, &read_prepare)?, AgentApprovalRule::Allow);
        assert_eq!(eval(&op_results, &other_output)?, AgentApprovalRule::Ask);

        // None of the share rules ever permit Execution.
        for rule in [
            share_prepare,
            ro_prepare,
            op_prepare,
            ro_results,
            op_results,
        ] {
            let engine = AgentApprovalPolicy::default()
                .with_proposed_rule(rule)?
                .shell_rule_engine()?;
            CancellationToken::new()
                .with_async_scope(async |scope| {
                    let decision = engine
                        .evaluate_rules(&exec, Timestamp::UNIX_EPOCH, &scope)
                        .await?;
                    assert!(
                        !matches!(decision, OperationAuthorizationDecision::Permit(_)),
                        "Disclosure rule must never permit execution: {decision:?}"
                    );
                    eyre::Ok(())
                })
                .await?;
        }

        // Passing a non-blank reason with share=true is rejected.
        assert!(
            DisclosureRuleScope::PrepareErrors
                .expression(&[read_prepare], true, Some("unexpected"))
                .is_err()
        );
        Ok(())
    }
}
