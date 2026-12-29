use crate::RuleTarget;
use crate::ShellRuleExpression;
use crate::StructuredRuleAction;
use crate::StructuredRuleCondition;
use crate::rule_operand::RuleOperand;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Lossless authoring subset of stateless rule source. Conditions are a
/// conjunction evaluated in their listed order. No stateful grant is created.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(deny_unknown_fields)]
pub struct StructuredRule {
    pub target: RuleTarget,
    pub conditions: Vec<StructuredRuleCondition>,
    pub action: StructuredRuleAction,
}

impl Default for StructuredRule {
    fn default() -> Self {
        Self {
            target: RuleTarget::Execute,
            conditions: Vec::new(),
            action: StructuredRuleAction::Abstain,
        }
    }
}

fn json_argument<T: Facet<'static>>(value: &T) -> Result<String> {
    Ok(ShellTokenStream::quote_argument(&facet_json::to_string(
        value,
    )?))
}

fn guard(condition: &str, body: &str) -> String {
    format!("if {{ {condition} }} {{ {body} }}")
}

fn tokens(source: &str) -> Result<Vec<ShellToken>> {
    ShellTokenStream::new(source).collect()
}

/// Strict token-tree comparison: no reconstruction of source we cannot model.
fn same_tokens(a: &str, b: &str) -> Result<bool> {
    // Older rules encoded a qualified operation as a JSON string. Accept
    // that spelling only for an exact comparison of the operation field.
    if a.trim_start().starts_with("$request.operation")
        && let Some((path, rhs)) = comparison(a)?
        && path == "$request.operation"
        && let Some((other_path, name)) = comparison(b)?
        && other_path == path
        && RuleOperand::is_operation_path(&name)
        && facet_json::from_str::<String>(&rhs).is_ok_and(|old| old == name)
    {
        return Ok(true);
    }
    let a = tokens(a)?;
    let b = tokens(b)?;
    if a.len() != b.len() {
        return Ok(false);
    }
    for (a, b) in a.iter().zip(&b) {
        let equal = match (a, b) {
            (ShellToken::Literal(a), ShellToken::Literal(b)) => a == b,
            (ShellToken::Block(a), ShellToken::Block(b)) => same_tokens(a, b)?,
            (ShellToken::Pipe, ShellToken::Pipe) => true,
            _ => false,
        };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Accept a single positive condition (no else, additional stages or commands).
fn unwrap_if(source: &str) -> Result<Option<(String, String)>> {
    match tokens(source)?.as_slice() {
        [
            ShellToken::Literal(command),
            ShellToken::Block(condition),
            ShellToken::Block(body),
        ] if command == "if" => Ok(Some((condition.clone(), body.clone()))),
        _ => Ok(None),
    }
}

fn comparison(source: &str) -> Result<Option<(String, String)>> {
    match tokens(source)?.as_slice() {
        [
            ShellToken::Literal(path),
            ShellToken::Pipe,
            ShellToken::Literal(command),
            ShellToken::Literal(rhs),
        ] if command == "is" => Ok(Some((path.clone(), rhs.clone()))),
        _ => Ok(None),
    }
}

fn valid_field(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
}

impl StructuredRule {
    /// Generate and statically validate source. Scope predicates restrict
    /// matching requests, not the lifetime or reuse of an authorization grant.
    pub fn to_expression(&self) -> Result<ShellRuleExpression> {
        ensure!(
            self.target != RuleTarget::Both,
            "choose one authorization boundary"
        );
        ensure!(
            self.conditions.len() <= 16,
            "at most 16 conditions in the structured subset"
        );
        ensure!(
            self.target == RuleTarget::Execute
                || !matches!(
                    self.action,
                    StructuredRuleAction::PermitAnyArguments
                        | StructuredRuleAction::PermitEquivalentArguments
                ),
            "argument permit flags require Execution"
        );
        let mut body: String = match &self.action {
            StructuredRuleAction::Permit => "permit".into(),
            StructuredRuleAction::PermitAnyArguments => "permit --any-args".into(),
            StructuredRuleAction::PermitEquivalentArguments => "permit --equivalent-args".into(),
            StructuredRuleAction::Deny { reason } => {
                ensure!(
                    !reason.trim().is_empty()
                        && !reason.starts_with('-')
                        && !reason.starts_with('$'),
                    "reason must be nonempty literal text, not an option or shell variable"
                );
                format!(
                    "deny --reason \"{}\"",
                    reason.replace('\\', "\\\\").replace('"', "\\\"")
                )
            }
            StructuredRuleAction::Ask => "require-review".into(),
            StructuredRuleAction::Abstain => String::new(),
        };
        for condition in self.conditions.iter().rev() {
            use StructuredRuleCondition::*;
            let predicate = match condition {
                Origin(origin) => {
                    ensure!(
                        self.target == RuleTarget::Execute,
                        "origin requires Execution in this subset"
                    );
                    format!("$request.origin | is ExecutionOrigin::{origin:?}")
                }
                Operation(operation) => {
                    ensure!(!operation.trim().is_empty(), "operation must not be empty");
                    format!(
                        "$request.operation | is {}",
                        RuleOperand::operation_argument(operation)?
                    )
                }
                ChatId(id) | NotebookId(id) => {
                    ensure!(
                        self.target == RuleTarget::Execute,
                        "caller ID requires Execution in this subset"
                    );
                    ensure!(!id.trim().is_empty(), "caller ID must not be empty");
                    let projection = if matches!(condition, ChatId(_)) {
                        "chat_id"
                    } else {
                        "notebook_id"
                    };
                    format!(
                        "$request.effective_caller().{projection}() | is {}",
                        json_argument(id)?
                    )
                }
                ReadOnly => "$request.read_only() | is true".into(),
                ExactArguments(arguments) => {
                    ensure!(
                        self.target == RuleTarget::Execute,
                        "canonical arguments require Execution"
                    );
                    format!(
                        "$request.canonical_arguments | is {}",
                        json_argument(arguments)?
                    )
                }
                ArgumentEquals { name, value } => {
                    ensure!(
                        self.target == RuleTarget::Execute,
                        "argument fields require Execution"
                    );
                    ensure!(valid_field(name), "unsupported canonical field name");
                    format!(
                        "$request.canonical_arguments.value.{name} | is {}",
                        json_argument(value)?
                    )
                }
                DisclosureOutcome(outcome) => {
                    ensure!(
                        self.target == RuleTarget::Disclose,
                        "outcome requires disclosure"
                    );
                    body = format!(
                        "$request | match ResultDisclosure {{ {} }}",
                        guard(
                            &format!(
                                "$variant.outcome_kind | is ResultDisclosureOutcomeKind::{outcome:?}"
                            ),
                            &body
                        )
                    );
                    continue;
                }
            };
            body = guard(&predicate, &body);
        }
        guard(
            if self.target == RuleTarget::Execute {
                "$request | is Execution"
            } else {
                "$request | is ResultDisclosure"
            },
            &body,
        )
        .parse()
    }

    /// Recognize only the generated, token-identical subset. Unknown source
    /// remains authoritative and must stay in the source editor.
    pub fn from_expression(expression: &ShellRuleExpression) -> Option<Self> {
        Self::recognize(expression).ok().flatten()
    }

    fn recognize(expression: &ShellRuleExpression) -> Result<Option<Self>> {
        let Some((boundary, mut body)) = unwrap_if(expression.as_str())? else {
            return Ok(None);
        };
        let target = if same_tokens(&boundary, "$request | is Execution")? {
            RuleTarget::Execute
        } else if same_tokens(&boundary, "$request | is ResultDisclosure")? {
            RuleTarget::Disclose
        } else {
            return Ok(None);
        };
        let mut conditions = Vec::new();
        loop {
            if conditions.len() > 16 {
                return Ok(None);
            }
            if let Some((condition, inner)) = unwrap_if(&body)? {
                let Some((path, rhs)) = comparison(&condition)? else {
                    return Ok(None);
                };
                use StructuredRuleCondition::*;
                let condition = match path.as_str() {
                    "$request.origin" => Origin(match rhs.as_str() {
                        "ExecutionOrigin::User" => ExecutionOrigin::User,
                        "ExecutionOrigin::Agent" => ExecutionOrigin::Agent,
                        _ => return Ok(None),
                    }),
                    "$request.operation" if RuleOperand::is_operation_path(&rhs) => Operation(rhs),
                    "$request.operation" => Operation(facet_json::from_str(&rhs)?),
                    "$request.effective_caller().chat_id()" => ChatId(facet_json::from_str(&rhs)?),
                    "$request.effective_caller().notebook_id()" => {
                        NotebookId(facet_json::from_str(&rhs)?)
                    }
                    "$request.read_only()" if rhs == "true" => ReadOnly,
                    "$request.canonical_arguments" => ExactArguments(facet_json::from_str(&rhs)?),
                    path => {
                        let Some(name) = path.strip_prefix("$request.canonical_arguments.value.")
                        else {
                            return Ok(None);
                        };
                        if !valid_field(name) {
                            return Ok(None);
                        }
                        ArgumentEquals {
                            name: name.into(),
                            value: facet_json::from_str(&rhs)?,
                        }
                    }
                };
                conditions.push(condition);
                body = inner;
                continue;
            }
            if let [
                ShellToken::Literal(request),
                ShellToken::Pipe,
                ShellToken::Literal(command),
                ShellToken::Literal(variant),
                ShellToken::Block(branch),
            ] = tokens(&body)?.as_slice()
                && request == "$request"
                && command == "match"
                && variant == "ResultDisclosure"
            {
                let Some((condition, inner)) = unwrap_if(branch)? else {
                    return Ok(None);
                };
                let Some((path, rhs)) = comparison(&condition)? else {
                    return Ok(None);
                };
                if path != "$variant.outcome_kind" {
                    return Ok(None);
                }
                let outcome = match rhs.as_str() {
                    "ResultDisclosureOutcomeKind::Output" => ResultDisclosureOutcomeKind::Output,
                    "ResultDisclosureOutcomeKind::ExecutionError" => {
                        ResultDisclosureOutcomeKind::ExecutionError
                    }
                    "ResultDisclosureOutcomeKind::PolicyDenied" => {
                        ResultDisclosureOutcomeKind::PolicyDenied
                    }
                    "ResultDisclosureOutcomeKind::PrepareError" => {
                        ResultDisclosureOutcomeKind::PrepareError
                    }
                    _ => return Ok(None),
                };
                conditions.push(StructuredRuleCondition::DisclosureOutcome(outcome));
                body = inner;
                continue;
            }
            break;
        }
        use StructuredRuleAction::*;
        let action = match tokens(&body)?.as_slice() {
            [] => Abstain,
            [ShellToken::Literal(command)] if command == "permit" => Permit,
            [ShellToken::Literal(command)] if command == "require-review" => Ask,
            [ShellToken::Literal(command), ShellToken::Literal(flag)]
                if command == "permit" && flag == "--any-args" =>
            {
                PermitAnyArguments
            }
            [ShellToken::Literal(command), ShellToken::Literal(flag)]
                if command == "permit" && flag == "--equivalent-args" =>
            {
                PermitEquivalentArguments
            }
            [
                ShellToken::Literal(command),
                ShellToken::Literal(flag),
                ShellToken::Literal(reason),
            ] if command == "deny" && flag == "--reason" => Deny {
                reason: reason.clone(),
            },
            _ => return Ok(None),
        };
        let structured = Self {
            target,
            conditions,
            action,
        };
        let candidate = structured.to_expression()?;
        if !same_tokens(expression.as_str(), candidate.as_str())? {
            return Ok(None);
        }
        Ok(Some(structured))
    }

    /// Read JSON for the authoring subset, rejecting additional fields.
    pub fn from_json(source: &str) -> Result<Self> {
        facet_json::from_str(source).map_err(|error| eyre!("invalid structured rule: {error}"))
    }
}

cloud_terrastodon_registry::register_thing!(StructuredRule);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StructuredRuleAction::*;
    use crate::StructuredRuleCondition::*;

    #[test]
    fn operation_paths_roundtrip_from_legacy_and_plain_rules() -> Result<()> {
        let old = r#"if { $request | is Execution } { if { $request.operation | is '"cloud_terrastodon_shell::help_command::HelpCommand"' } { permit --any-args } }"#.parse()?;
        let rule = StructuredRule::from_expression(&old).unwrap();
        let plain = rule.to_expression()?;
        assert!(plain.as_str().contains(
            "$request.operation | is cloud_terrastodon_shell::help_command::HelpCommand"
        ));
        assert_eq!(StructuredRule::from_expression(&plain), Some(rule));
        Ok(())
    }

    #[test]
    fn structured_roundtrips_positive_guards_and_distinct_actions() {
        for action in [
            Permit,
            PermitAnyArguments,
            PermitEquivalentArguments,
            Ask,
            Abstain,
            Deny {
                reason: "quoted \"value\"; | braces { }".into(),
            },
        ] {
            let rule = StructuredRule {
                target: RuleTarget::Execute,
                conditions: vec![
                    Origin(ExecutionOrigin::Agent),
                    Operation("help; | \"inert\"".into()),
                    ChatId("X".into()),
                    NotebookId("Y".into()),
                    ReadOnly,
                    ExactArguments(
                        cloud_terrastodon_execution::CanonicalOperationArguments::from_json_str(
                            r#"{"command":["az"],"short":false}"#,
                        )
                        .unwrap(),
                    ),
                ],
                action,
            };
            let source = rule.to_expression().unwrap();
            assert_eq!(StructuredRule::from_expression(&source), Some(rule));
        }
    }

    #[test]
    fn typed_disclosure_outcomes_roundtrip() {
        for outcome in [
            ResultDisclosureOutcomeKind::Output,
            ResultDisclosureOutcomeKind::ExecutionError,
            ResultDisclosureOutcomeKind::PrepareError,
        ] {
            let rule = StructuredRule {
                target: RuleTarget::Disclose,
                conditions: vec![ReadOnly, DisclosureOutcome(outcome)],
                action: Permit,
            };
            assert_eq!(
                StructuredRule::from_expression(&rule.to_expression().unwrap()),
                Some(rule)
            );
        }
    }

    #[tokio::test]
    async fn caller_guards_and_explicit_ask_match_only_the_reviewed_notebook() -> Result<()> {
        use crate::CloudTerrastodonShellExpression;
        use crate::ShellRuleEngine;
        use crate::ShellRuleEntry;
        use cloud_terrastodon_execution::CallerPrincipal;
        use cloud_terrastodon_execution::OperationAuthorizationDecision as Decision;
        use jiff::Timestamp;
        use teamy_cancellation::CancellationToken;
        let mut request = "echo hello"
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .to_decision_request(ExecutionOrigin::Agent, Default::default());
        request.scope_context.thread_id = Some("other-chat".into());
        request.scope_context.notebook_id = Some("expected-notebook".into());
        request.caller = Some(CallerPrincipal::NotebookCell {
            notebook_id: "expected-notebook".into(),
            cell_id: "sample-cell".into(),
            origin: ExecutionOrigin::Agent,
            chat_id: Some("expected-chat".into()),
        });
        let rule = StructuredRule {
            target: RuleTarget::Execute,
            conditions: vec![
                Origin(ExecutionOrigin::Agent),
                Operation(request.operation.clone()),
                ChatId("expected-chat".into()),
                NotebookId("expected-notebook".into()),
            ],
            action: Ask,
        };
        let expression = rule.to_expression()?;
        let engine = ShellRuleEngine::new(vec![ShellRuleEntry {
            revision: None,
            id: "structured-ask".parse()?,
            expression,
        }]);
        CancellationToken::new()
            .with_async_scope(async |scope| {
                assert!(matches!(
                    engine
                        .evaluate_at(&request, Timestamp::UNIX_EPOCH, &scope)
                        .await?,
                    Decision::Ask(_)
                ));
                // Scope context still matches but the authenticated caller no longer does.
                request.caller = Some(CallerPrincipal::NotebookCell {
                    notebook_id: "different-notebook".into(),
                    cell_id: "sample-cell".into(),
                    origin: ExecutionOrigin::Agent,
                    chat_id: Some("expected-chat".into()),
                });
                assert!(matches!(
                    engine
                        .evaluate_at(&request, Timestamp::UNIX_EPOCH, &scope)
                        .await?,
                    Decision::Abstain
                ));
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn alternative_branches_stay_source_only() {
        for source in [
            "if { $request | is Execution } { permit } else { require-review }",
            "if { $request | is Execution } { if { $request.read_only() | is false } { permit } }",
            "if { $request | is Execution } { permit; require-review }",
            "if { $request | is Execution } { permit --scope thread }",
            "permit",
        ] {
            let source: ShellRuleExpression = source.parse().unwrap();
            assert!(
                StructuredRule::from_expression(&source).is_none(),
                "{}",
                source.as_str()
            );
        }
        let illegal = StructuredRule {
            target: RuleTarget::Execute,
            conditions: vec![DisclosureOutcome(ResultDisclosureOutcomeKind::Output)],
            action: Permit,
        };
        assert!(illegal.to_expression().is_err());
    }
}
