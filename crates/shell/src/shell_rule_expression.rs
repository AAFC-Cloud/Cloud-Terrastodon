use crate::AgentApprovalRule;
use crate::AgentShellCommand;
use crate::CloudTerrastodonShellContext;
use crate::CloudTerrastodonShellExpression;
use crate::DenyCommand;
use crate::IfCommand;
use crate::MapCommand;
use crate::PermitCommand;
use crate::SelectCommand;
use crate::ShellVariables;
use crate::extend_command::ExtendCommand;
use crate::file_path_normalization::canonical_directory_root;
use crate::from_json_command::FromJsonCommand;
use crate::is_command::IsCommand;
use crate::rule_operand::RuleOperand;
use crate::rule_request_path::RuleRequestPath;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_variable_reference::ShellVariableReference;
use crate::value_command::ValueCommand;
use crate::variable_set_command::VariableSetCommand;
use crate::where_command::WhereCommand;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet_value::Value;
use jiff::Timestamp;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::Weak;

/// A statically validated `ct` shell expression evaluated as an authorization rule.
///
/// The raw source string is kept private so every constructed or deserialized
/// value passes syntax parsing and rule-evaluation static validation.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String, json::proxy = Arc<str>)]
pub struct ShellRuleExpression(Arc<str>);

impl ShellRuleExpression {
    pub(crate) const CHAT_SCOPE_ID: &str = "built-in:chat-scope";
    fn chat_scope() -> Result<Self> {
        use crate::SafetyHistoryArgs;
        use crate::agent_chat::*;
        use cloud_terrastodon_registry::canonical_operation_name;
        let scoped = [
            AgentChatWaitArgs::SHAPE,
            AgentChatSupersedeArgs::SHAPE,
            AgentChatResumeArgs::SHAPE,
            AgentChatSendArgs::SHAPE,
            AgentChatLimitsSetArgs::SHAPE,
            AgentChatContextUsageArgs::SHAPE,
            AgentChatContextAutoMeterArgs::SHAPE,
            AgentChatPermissionsArgs::SHAPE,
            AgentChatToolCallReplaceArgs::SHAPE,
            AgentChatStepArgs::SHAPE,
            AgentChatToolCallDenyArgs::SHAPE,
            AgentChatPauseArgs::SHAPE,
            AgentChatContextImportArgs::SHAPE,
            AgentChatContextEditArgs::SHAPE,
            AgentChatContextRemoveArgs::SHAPE,
            AgentChatContextCreateArgs::SHAPE,
            AgentChatCancelArgs::SHAPE,
            AgentChatContextCommitArgs::SHAPE,
            AgentChatModelArgs::SHAPE,
            AgentChatDriverStartArgs::SHAPE,
            AgentChatForkRestoreArgs::SHAPE,
            AgentChatDriverResetArgs::SHAPE,
            AgentChatDriverSetArgs::SHAPE,
            AgentChatForkCreateArgs::SHAPE,
            AgentChatRenameArgs::SHAPE,
            AgentChatDeleteArgs::SHAPE,
            AgentChatStatusArgs::SHAPE,
            AgentChatShowArgs::SHAPE,
            AgentChatExportArgs::SHAPE,
            AgentChatTranscriptArgs::SHAPE,
            AgentChatDriverShowArgs::SHAPE,
            AgentChatEventListArgs::SHAPE,
            AgentChatEventWatchArgs::SHAPE,
            AgentChatLimitsShowArgs::SHAPE,
            AgentChatLimitsWatchArgs::SHAPE,
            AgentChatMessageListArgs::SHAPE,
            AgentChatContextListArgs::SHAPE,
            AgentChatContextShowArgs::SHAPE,
            AgentChatContextDiffArgs::SHAPE,
            AgentChatContextExportArgs::SHAPE,
            AgentChatForkShowArgs::SHAPE,
            AgentChatToolListArgs::SHAPE,
            AgentChatToolCallListArgs::SHAPE,
            AgentChatToolCallShowArgs::SHAPE,
        ]
        .map(canonical_operation_name);
        let inventory = ShellTokenStream::quote_argument(&facet_json::to_string(
            &[AgentChatListArgs::SHAPE, SafetyHistoryArgs::SHAPE]
                .map(canonical_operation_name)
                .to_vec(),
        )?);
        let private = [
            AgentChatDraftListArgs::SHAPE,
            AgentChatDraftCreateArgs::SHAPE,
            AgentChatDraftCancelArgs::SHAPE,
            AgentChatDraftDequeueArgs::SHAPE,
            AgentChatDraftEditArgs::SHAPE,
            AgentChatDraftQueueArgs::SHAPE,
            AgentChatDraftRemoveArgs::SHAPE,
            AgentChatDraftReorderArgs::SHAPE,
        ]
        .map(canonical_operation_name);
        let private = ShellTokenStream::quote_argument(&facet_json::to_string(&private.to_vec())?);
        let scoped = ShellTokenStream::quote_argument(&facet_json::to_string(&scoped.to_vec())?);
        format!(r#"if {{ $request | is Execution }} {{ if {{ $request.origin | is ExecutionOrigin::Agent }} {{
            if {{ $request.operation | is --one-of {private} }} {{ deny --reason "Unsent drafts are private" }};
            if {{ $chat_access_granted | is false }} {{
                if {{ $request.operation | is --one-of {inventory} }} {{ deny --reason "Chat inventories require an explicit grant" }};
                if {{ $request.operation | is --one-of {scoped} }} {{
                    if {{ $request.canonical_arguments.value.chat_id | is $request.effective_caller().chat_id() | is false }} {{ deny --reason "Agents can read only their own chat" }}
                }}
            }}
        }} }}"#).split_whitespace().collect::<Vec<_>>().join(" ").parse()
    }
    /// Stable rule ID for the shipped Azure explicit-identity rule.
    pub const BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID: &str = "built-in:azure-explicit-identity";

    /// Human-readable description for the shipped Azure explicit-identity rule.
    pub const BUILT_IN_AZURE_EXPLICIT_IDENTITY_DESCRIPTION: &str =
        "Require an explicit Azure account and tenant.";

    /// Shipped `ct` shell rule requiring explicit `--tenant` and `--account` on agent Azure commands.
    pub const BUILT_IN_AZURE_EXPLICIT_IDENTITY_EXPRESSION: &str = concat!(
        r#"if { $request | is Execution } { "#,
        r#"if { $request.origin | is ExecutionOrigin::Agent } { "#,
        r#"if { $request.argument_shapes | where { $_ == "cloud_terrastodon_auth_cli::azure_authentication_cli::AzureAuthenticationArgs" } | count | is >= 1 } { "#,
        r#"if { $request.canonical_arguments | is null } { "#,
        r#"deny --reason "agent Azure commands require an explicit --tenant and --account" "#,
        r#"} else { "#,
        r#"if { $request.canonical_arguments.value.tenant | is unset } { "#,
        r#"deny --reason "agent Azure commands require an explicit --tenant" "#,
        r#"}; "#,
        r#"if { $request.canonical_arguments.value.account | is unset } { "#,
        r#"deny --reason "agent Azure commands require an explicit --account" "#,
        r#"} "#,
        r#"} "#,
        r#"} "#,
        r#"} "#,
        r#"}"#,
    );

    pub(crate) const CONFIRMATION_ID: &str = "built-in:interactive-approval";

    fn interactive_approval() -> Result<Self> {
        let operations = crate::ShellCommandContextRequirement::interactive_operations()?;
        let values = ShellTokenStream::quote_argument(&facet_json::to_string(&operations)?);
        format!(r#"if {{ $request | is Execution }} {{ if {{ $request.origin | is ExecutionOrigin::Agent }} {{ if {{ $request.operation | is --one-of {values} }} {{ require-review }} }} }}"#).parse()
    }

    /// Stable rule ID for the shipped Azure DevOps explicit-identity rule.
    pub const BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID: &str =
        "built-in:azure-devops-explicit-identity";

    /// Human-readable description for the shipped Azure DevOps explicit-identity rule.
    pub const BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_DESCRIPTION: &str =
        "Require an explicit Azure DevOps account and a tenant or PAT selection.";

    /// Shipped `ct` shell rule requiring explicit `--account` and `--tenant` or `--auth-source pat`
    /// on agent Azure DevOps commands.
    pub const BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_EXPRESSION: &str = concat!(
        r#"if { $request | is Execution } { "#,
        r#"if { $request.origin | is ExecutionOrigin::Agent } { "#,
        r#"if { $request.argument_shapes | where { $_ == "cloud_terrastodon_auth_cli::azure_devops_authentication_cli::AzureDevOpsAuthenticationArgs" } | count | is >= 1 } { "#,
        r#"if { $request.canonical_arguments | is null } { "#,
        r#"deny --reason "agent Azure DevOps commands require an explicit --account and a --tenant or --auth-source pat" "#,
        r#"} else { "#,
        r#"if { $request.canonical_arguments.value.account | is unset } { "#,
        r#"deny --reason "agent Azure DevOps commands require an explicit --account" "#,
        r#"}; "#,
        r#"if { $request.canonical_arguments.value.tenant | is unset } { "#,
        r#"if { $request.canonical_arguments.value.auth_source | is not pat } { "#,
        r#"deny --reason "agent Azure DevOps commands require an explicit --tenant or --auth-source pat" "#,
        r#"} "#,
        r#"} "#,
        r#"} "#,
        r#"} "#,
        r#"} "#,
        r#"}"#,
    );

    /// The rule source is also its persisted form. Only replace the directory
    /// tokens, preserving surrounding quoting, predicates and literal messages.
    fn normalize_directory_roots(source: &str) -> Result<Cow<'_, str>> {
        if !source.contains("read-under") && !source.contains("create-new-under") {
            return Ok(Cow::Borrowed(source));
        }
        let mut tokens = ShellTokenStream::new(source);
        let mut rewritten = String::new();
        let mut copied = 0;
        let mut command = None;
        while !tokens.remainder().is_empty() {
            let start = source.len() - tokens.remainder().trim_start().len();
            let Some(token) = tokens.next().transpose()? else {
                break;
            };
            let replacement = match token {
                ShellToken::Pipe | ShellToken::Semicolon => {
                    command = None;
                    continue;
                }
                ShellToken::Block(body)
                    if matches!(command.as_deref(), Some("if" | "var" | "variable")) =>
                {
                    format!("{{{}}}", Self::normalize_directory_roots(&body)?)
                }
                ShellToken::Literal(arg) if command.is_none() => {
                    if let Some((_, rhs)) = ShellVariableReference::assignment(&source[start..]) {
                        tokens =
                            ShellTokenStream::new(&source[source.trim_end().len() - rhs.len()..]);
                        continue;
                    }
                    if arg != "ct" {
                        command = Some(arg);
                    }
                    continue;
                }
                ShellToken::Literal(arg)
                    if command.as_deref() == Some("if")
                        && (arg.contains("read-under") || arg.contains("create-new-under")) =>
                {
                    ShellTokenStream::quote_argument(&Self::normalize_directory_roots(&arg)?)
                }
                ShellToken::Literal(arg) if command.as_deref() == Some("permit") => {
                    if matches!(
                        arg.as_str(),
                        "--message"
                            | "--stop-after"
                            | "--name-prefix"
                            | "--timespan"
                            | "--timeout"
                            | "--max-uses"
                            | "--scope"
                    ) {
                        tokens
                            .next()
                            .transpose()?
                            .ok_or_else(|| eyre::eyre!("Missing argument after {arg}"))?;
                        continue;
                    }
                    let (flag, path) = if arg == "--read-under" || arg == "--create-new-under" {
                        let Some(ShellToken::Literal(path)) = tokens.next().transpose()? else {
                            bail!("permit {arg} requires a directory");
                        };
                        (arg.as_str(), path)
                    } else if let Some(path) = arg.strip_prefix("--read-under=") {
                        ("--read-under", path.to_owned())
                    } else if let Some(path) = arg.strip_prefix("--create-new-under=") {
                        ("--create-new-under", path.to_owned())
                    } else {
                        continue;
                    };
                    let root = canonical_directory_root(Path::new(&path), flag)?;
                    let root = root
                        .to_str()
                        .ok_or_else(|| eyre::eyre!("Invalid root encoding"))?;
                    let escaped = root.replace('\\', "\\\\").replace('"', "\\\"");
                    format!("{flag} \"{escaped}\"")
                }
                _ => continue,
            };
            rewritten.push_str(&source[copied..start]);
            rewritten.push_str(&replacement);
            copied = source.len() - tokens.remainder().len();
        }
        rewritten.push_str(&source[copied..]);
        Ok(Cow::Owned(rewritten))
    }

    /// Borrow the validated `ct` shell rule expression source.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Keep conditions inline and indent the following branch blocks. Copy token
    /// spelling from the source so quotes, JSON and literal separators survive.
    pub fn diagnostic_definition(&self) -> String {
        fn render(source: &str, indent: &str, output: &mut String) -> Result<()> {
            let mut tokens = ShellTokenStream::new(source);
            let mut separator = "";
            let mut at_start = true;
            let mut conditional = false;
            let mut blocks = 0;
            let mut explicit_else = false;
            loop {
                let remaining = tokens.remainder().trim_start();
                let Some(token) = tokens.next().transpose()? else {
                    return Ok(());
                };
                let spelling = &remaining[..remaining.len() - tokens.remainder().len()];
                if matches!(token, ShellToken::Semicolon | ShellToken::Pipe) {
                    if matches!(token, ShellToken::Semicolon) {
                        output.push(';');
                        separator = indent;
                    } else {
                        output.push_str(" |");
                        separator = " ";
                    }
                    at_start = true;
                    conditional = false;
                    blocks = 0;
                    explicit_else = false;
                    continue;
                }
                output.push_str(separator);
                separator = " ";
                if at_start && spelling != "ct" {
                    conditional = spelling == "if";
                    at_start = false;
                }
                if conditional && let ShellToken::Block(body) = &token {
                    blocks += 1;
                    if blocks == 3 && !explicit_else {
                        output.push_str("else ");
                    }
                    if blocks > 1 && !body.trim().is_empty() {
                        let nested = format!("{indent}    ");
                        output.push('{');
                        output.push_str(&nested);
                        render(body, &nested, output)?;
                        output.push_str(indent);
                        output.push('}');
                        continue;
                    }
                }
                explicit_else = spelling == "else";
                output.push_str(spelling);
            }
        }

        let mut output = String::new();
        // Formatting must never replace the original denial with a parsing error.
        if render(self.as_str(), "\n", &mut output).is_err() {
            return self.to_string();
        }
        output
    }

    /// Return the shipped built-in authorization rules as `(id, revision, description, expression)`.
    pub fn shipped_built_ins() -> Result<Vec<(&'static str, u32, &'static str, Self)>> {
        type ShippedBuiltIn = (&'static str, u32, &'static str, ShellRuleExpression);
        static SHIPPED: Mutex<Option<Vec<ShippedBuiltIn>>> = Mutex::new(None);
        let mut guard = SHIPPED
            .lock()
            .map_err(|_| eyre::eyre!("shipped built-in rule cache lock poisoned"))?;
        if let Some(cached) = guard.as_ref() {
            return Ok(cached.clone());
        }
        let built_ins = vec![
            (
                Self::BUILT_IN_AZURE_EXPLICIT_IDENTITY_ID,
                5,
                Self::BUILT_IN_AZURE_EXPLICIT_IDENTITY_DESCRIPTION,
                Self::BUILT_IN_AZURE_EXPLICIT_IDENTITY_EXPRESSION
                    .parse()
                    .wrap_err("validating built-in:azure-explicit-identity expression")?,
            ),
            (
                Self::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID,
                5,
                Self::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_DESCRIPTION,
                Self::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_EXPRESSION
                    .parse()
                    .wrap_err("validating built-in:azure-devops-explicit-identity expression")?,
            ),
            (
                Self::CONFIRMATION_ID,
                4,
                "Require fresh approval for interactive agent operations",
                Self::interactive_approval()?,
            ),
            (
                Self::CHAT_SCOPE_ID,
                9,
                "Protect chat ownership and private drafts",
                Self::chat_scope()?,
            ),
        ];
        *guard = Some(built_ins.clone());
        Ok(built_ins)
    }

    /// Migrate a rule persisted with an external legacy `RuleTarget` into an
    /// explicit `$request` variant gate so execution permits never leak into
    /// model disclosure and vice versa.
    pub fn wrap_for_legacy_target(self, target: crate::RuleTarget) -> Result<Self> {
        match target {
            crate::RuleTarget::Both => Ok(self),
            crate::RuleTarget::Execute => {
                format!("if {{ $request | is Execution }} {{ {} }}", self.as_str()).parse()
            }
            crate::RuleTarget::Disclose => format!(
                "if {{ $request | is ResultDisclosure }} {{ {} }}",
                self.as_str()
            )
            .parse(),
        }
    }

    /// Values available for an agent denial. Never copy hidden inputs into rule source.
    pub fn denial_arguments(
        request: &OperationAuthorizationDecisionRequest,
    ) -> Result<BTreeMap<String, String>> {
        if request.origin != ExecutionOrigin::Agent || request.has_hidden_inputs() {
            return Ok(BTreeMap::new());
        }
        let mut values = BTreeMap::new();
        if let Some(args) = request
            .canonical_arguments
            .as_ref()
            .and_then(|a| a.value.as_object())
        {
            let mut pending = vec![(String::new(), args)];
            while let Some((prefix, object)) = pending.pop() {
                for (key, value) in object.iter() {
                    let name = key.as_str();
                    if !value.is_null()
                        && !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                    {
                        let path = format!("{prefix}{name}");
                        if let Some(nested) = value.as_object() {
                            pending.push((format!("{path}."), nested));
                        }
                        values.insert(path, facet_json::to_string(value)?);
                    }
                }
            }
        }
        Ok(values)
    }

    /// Deny agent requests matching every selected canonical value, ignoring other arguments.
    /// The caller must explicitly opt in to matching the same fields across commands.
    pub fn for_agent_denial(
        request: &OperationAuthorizationDecisionRequest,
        fields: &[String],
        all_commands: bool,
    ) -> Result<Self> {
        Self::for_agent_fields(request, fields, AgentApprovalRule::Deny, all_commands)
    }

    /// Match every field within a group and stop at the first matching group.
    pub fn for_agent_denial_groups(
        request: &OperationAuthorizationDecisionRequest,
        groups: &[Vec<String>],
        all_commands: bool,
        until: Option<Timestamp>,
        message: Option<&str>,
    ) -> Result<Self> {
        ensure!(!groups.is_empty(), "Choose an argument group");
        if let [fields] = groups
            && until.is_none()
            && message.is_none()
        {
            return Self::for_agent_denial(request, fields, all_commands);
        }
        let values = Self::denial_arguments(request)?;
        let message = message
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or("Command execution was explicitly denied by a rule.");
        let mut action = ShellTokenStream::quote_argument(&format!("--reason={message}"));
        action.insert_str(0, "deny ");
        if let Some(end) = until {
            action.push_str(&format!(" --until {end}"));
        }
        let mut body = String::new();
        for fields in groups.iter().rev() {
            cloud_terrastodon_execution::OperationAuthorizationArgumentMatch::selected_fields(
                request, fields,
            )?;
            let mut predicate = String::new();
            for name in fields.iter().rev() {
                let expected = values
                    .get(name)
                    .ok_or_else(|| eyre::eyre!("Unavailable argument {name}"))?;
                let arg = ShellTokenStream::quote_argument(expected);
                let test = format!("$request.canonical_arguments.value.{name} | is {arg}");
                predicate = if predicate.is_empty() {
                    test
                } else {
                    format!("if {{ {test} }} {{ {predicate} }}")
                };
            }
            let branch = format!("if {{ {predicate} }} {{ {action} }}");
            body = if body.is_empty() {
                branch
            } else {
                format!("{branch} else {{ {body} }}")
            };
        }
        if !all_commands {
            let operation = RuleOperand::operation_argument(&request.operation)?;
            body = format!("if {{ $request.operation | is {operation} }} {{ {body} }}");
        }
        format!("if {{ $request | is Execution }} {{ if {{ $request.origin | is ExecutionOrigin::Agent }} {{ {body} }} }}").parse()
    }

    pub fn for_agent_fields(
        request: &OperationAuthorizationDecisionRequest,
        fields: &[String],
        action: AgentApprovalRule,
        all_commands: bool,
    ) -> Result<Self> {
        ensure!(
            !all_commands || action == AgentApprovalRule::Deny,
            "Only denials may span unrelated schemas"
        );
        cloud_terrastodon_execution::OperationAuthorizationArgumentMatch::selected_fields(
            request, fields,
        )?;
        let values = Self::denial_arguments(request)?;
        let mut body = match action {
            AgentApprovalRule::Allow => "permit --equivalent-args",
            AgentApprovalRule::Deny => r#"deny --reason "Denied by saved agent argument rule""#,
            AgentApprovalRule::Ask => "require-review",
        }
        .to_owned();
        for name in fields.iter().rev() {
            let expected = values
                .get(name)
                .ok_or_else(|| eyre::eyre!("Unavailable argument {name}"))?;
            let arg = ShellTokenStream::quote_argument(expected);
            body = format!(
                "if {{ $request.canonical_arguments.value.{name} | is {arg} }} {{ {body} }}"
            );
        }
        if !all_commands {
            let operation = RuleOperand::operation_argument(&request.operation)?;
            body = format!("if {{ $request.operation | is {operation} }} {{ {body} }}");
        }
        format!(r#"if {{ $request | is Execution }} {{ if {{ $request.origin | is ExecutionOrigin::Agent }} {{ {body} }} }}"#).parse()
    }

    /// Construct a validated `ct` shell rule expression matching `operation` and optional
    /// structurally equivalent `canonical_arguments` with the requested `action`.
    pub fn for_operation_decision(
        operation: &str,
        canonical_arguments: Option<&CanonicalOperationArguments>,
        action: AgentApprovalRule,
    ) -> Result<Self> {
        Self::operation_decision(operation, canonical_arguments, action, None)
    }

    /// Save a conditional rule. Each matching invocation gets a permit for its exact arguments.
    pub fn for_varying_arguments(
        operation: &str,
        reviewed: &CanonicalOperationArguments,
        fields: &[String],
    ) -> Result<Self> {
        let constraint =
            cloud_terrastodon_execution::OperationAuthorizationArgumentMatch::ExceptFields {
                reviewed: reviewed.clone(),
                fields: fields.to_vec(),
            };
        ensure!(
            constraint.matches_arguments(Some(reviewed)),
            "Choose one or more existing arguments to vary"
        );
        Self::operation_decision(
            operation,
            Some(reviewed),
            AgentApprovalRule::Allow,
            Some(fields),
        )
    }

    fn operation_decision(
        operation: &str,
        canonical_arguments: Option<&CanonicalOperationArguments>,
        action: AgentApprovalRule,
        fields: Option<&[String]>,
    ) -> Result<Self> {
        let operation = operation.trim();
        ensure!(!operation.is_empty(), "operation name cannot be empty");

        let operation_arg = RuleOperand::operation_argument(operation)?;

        let decision_body = match action {
            AgentApprovalRule::Allow => {
                if canonical_arguments.is_some() {
                    "permit --equivalent-args".to_owned()
                } else {
                    "permit --any-args".to_owned()
                }
            }
            AgentApprovalRule::Deny => {
                let reason = format!("Denied by rule for {operation}");
                let reason_arg = ShellTokenStream::quote_argument(&reason);
                format!("deny --reason {reason_arg}")
            }
            AgentApprovalRule::Ask => "require-review".to_owned(),
        };

        let inner_branch = match canonical_arguments {
            Some(expected) => {
                let expected_json = facet_json::to_string(expected)
                    .wrap_err("encoding canonical arguments for shell rule expression")?;
                let mut expected_arg = ShellTokenStream::quote_argument(&expected_json);
                if let Some(fields) = fields {
                    let names =
                        ShellTokenStream::quote_argument(&facet_json::to_string(&fields.to_vec())?);
                    expected_arg.push_str(" --except-arguments ");
                    expected_arg.push_str(&names);
                }
                format!(
                    "if {{ $request.canonical_arguments | is {expected_arg} }} {{ {decision_body} }}"
                )
            }
            None => decision_body,
        };

        format!("if {{ $request | is Execution }} {{ if {{ $request.operation | is {operation_arg} }} {{ {inner_branch} }} }}").parse()
    }
}

/// Statically verify that a single parsed shell stage is admissible inside the
/// isolated rule-evaluation subshell, including recursive branch validation for `if`.
pub(crate) fn validate_stage_for_rule_evaluation(
    stage: &ShellPipelineStage,
    request_path: Option<&RuleRequestPath<'_>>,
) -> Result<()> {
    let Some(args) = stage.args().planning_arguments()? else {
        bail!(
            "shell stage {} (`{}`) is unavailable in the rule-evaluation context",
            stage.position,
            stage.command_path
        );
    };
    let command = AgentShellCommand::for_shape(args.shape())?;
    command
        .require_context(&CloudTerrastodonShellContext::rule_evaluation())
        .wrap_err_with(|| format!("shell stage {} (`{}`)", stage.position, stage.command_path))?;

    if let Ok(permit) = args.get::<PermitCommand>() {
        permit.validate_flags().wrap_err_with(|| {
            format!(
                "validating shell stage {} (`{}`)",
                stage.position, stage.command_path
            )
        })?;
    } else if let Ok(deny) = args.get::<DenyCommand>() {
        deny.validate_flags().wrap_err_with(|| {
            format!(
                "validating shell stage {} (`{}`)",
                stage.position, stage.command_path
            )
        })?;
    } else if let Ok(if_command) = args.get::<IfCommand>() {
        let condition = if_command.parse_cached_condition().wrap_err_with(|| {
            format!(
                "parsing condition for shell stage {} (`{}`)",
                stage.position, stage.command_path
            )
        })?;
        let then_branch = if_command.parse_cached_then_branch().wrap_err_with(|| {
            format!(
                "parsing then-branch for shell stage {} (`{}`)",
                stage.position, stage.command_path
            )
        })?;
        let else_branch = if_command.parse_cached_else_branch().wrap_err_with(|| {
            format!(
                "parsing else-branch for shell stage {} (`{}`)",
                stage.position, stage.command_path
            )
        })?;
        condition
            .validate_for_rule_evaluation()
            .wrap_err("validating if condition for rule evaluation")?;
        if let Some(then_branch) = then_branch {
            then_branch
                .validate_for_rule_evaluation()
                .wrap_err("validating if then-branch for rule evaluation")?;
        }
        if let Some(else_branch) = else_branch {
            else_branch
                .validate_for_rule_evaluation()
                .wrap_err("validating if else-branch for rule evaluation")?;
        }
    } else if let Ok(is_command) = args.get::<IsCommand>() {
        is_command.prepare_in_rule(request_path)?;
    } else if let Ok(where_command) = args.get::<WhereCommand>()
        && !where_command.expression.is_empty()
    {
        let program = where_command.program()?;
        ShellRowOperation::Filter.validate(&program)?;
        require_pure_row_program(&program, &command.name)?;
    } else if let Ok(where_variant) =
        args.get::<crate::where_variant_command::WhereVariantCommand>()
    {
        where_variant.prepare()?;
        if let Some(branch) = where_variant.parse_cached_body()? {
            branch
                .validate_for_rule_evaluation()
                .wrap_err("validating match branch for rule evaluation")?;
        }
    } else if let Ok(select_command) = args.get::<SelectCommand>() {
        if let Some(program) = select_command.row_program()? {
            require_pure_row_program(&program, &command.name)?;
        } else {
            select_command.selection_text()?;
        }
    } else if let Ok(map_command) = args.get::<MapCommand>() {
        map_command.row_operation()?;
        if let Some(program) = map_command.selection.row_program()? {
            require_pure_row_program(&program, &command.name)?;
        } else {
            map_command.selection.selection_text()?;
        }
    } else if let Ok(extend_command) = args.get::<ExtendCommand>() {
        let program = extend_command.program()?;
        ShellRowOperation::Extend.validate(&program)?;
        require_pure_row_program(&program, &command.name)?;
    } else if let Ok(from_json) = args.get::<FromJsonCommand>() {
        from_json.prepare()?;
    } else if let Ok(value_command) = args.get::<ValueCommand>() {
        value_command.prepare()?;
    } else if let Ok(variable_set) = args.get::<VariableSetCommand>() {
        ShellVariables::validate_name(&variable_set.name)?;
        if let Some(json) = &variable_set.json {
            facet_json::from_str::<Value>(json).wrap_err("reading the variable's JSON value")?;
        }
    }

    Ok(())
}

fn require_pure_row_program(program: &ShellRowProgram, command_name: &str) -> Result<()> {
    let uses_commands = match program {
        ShellRowProgram::Expression(expression) => expression.uses_commands(),
        ShellRowProgram::Record(fields) => fields
            .iter()
            .any(|(_, expression)| expression.uses_commands()),
    };
    ensure!(
        !uses_commands,
        "{command_name} inside a rule expression cannot invoke nested commands"
    );
    Ok(())
}

impl FromStr for ShellRuleExpression {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        let normalized = Self::normalize_directory_roots(value)?;
        Self::validated(normalized.trim())
    }
}

impl ShellRuleExpression {
    fn validated(trimmed: &str) -> Result<Self> {
        ensure!(!trimmed.is_empty(), "shell rule expression cannot be empty");
        static VALIDATED: LazyLock<Mutex<HashMap<String, Weak<str>>>> =
            LazyLock::new(Default::default);
        if let Some(source) = VALIDATED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(trimmed)
            .and_then(Weak::upgrade)
        {
            return Ok(Self(source));
        }
        let source: Arc<str> = trimmed.into();
        CloudTerrastodonShellExpression::with_rule_source(&source, || {
            let expression = CloudTerrastodonShellExpression::parse_cached_rule_expression(trimmed)
                .wrap_err("parsing shell rule expression")?;
            expression
                .validate_for_rule_evaluation()
                .wrap_err("validating shell rule expression for rule evaluation")
        })?;
        let mut validated = VALIDATED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        validated.retain(|_, live| live.strong_count() > 0);
        validated.insert(trimmed.to_owned(), Arc::downgrade(&source));
        Ok(Self(source))
    }
}

impl fmt::Display for ShellRuleExpression {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

// The persisted JSON source already names the reviewed directory. Resolving
// it again could silently transfer a grant to a replacement symlink or junction.
// Static validation still rejects relative paths and parent traversal.
impl TryFrom<Arc<str>> for ShellRuleExpression {
    type Error = Report;

    fn try_from(value: Arc<str>) -> Result<Self> {
        Self::validated(value.trim())
    }
}

impl From<&ShellRuleExpression> for Arc<str> {
    fn from(value: &ShellRuleExpression) -> Self {
        Arc::clone(&value.0)
    }
}

impl TryFrom<String> for ShellRuleExpression {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&ShellRuleExpression> for String {
    fn from(value: &ShellRuleExpression) -> Self {
        value.0.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(ShellRuleExpression);
#[test]
fn rejects_stateless_budgets() {
    for input in ["permit --max-uses 1", "permit --timespan PT8H"] {
        let error = input.parse::<ShellRuleExpression>().unwrap_err();
        assert!(format!("{error:#}").contains("review respond"));
    }
    assert!(
        "permit --timeout 30s"
            .parse::<ShellRuleExpression>()
            .is_ok()
    );
}
