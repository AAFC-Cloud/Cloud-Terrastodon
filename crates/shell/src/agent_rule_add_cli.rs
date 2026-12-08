use crate::AgentApprovalRule;
use crate::AgentApprovalStore;
use crate::AgentCommandRule;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
#[cfg(test)]
use figue::ToArgs;
use std::collections::BTreeMap;
use teamy_cancellation::CancellationScope;

/// Propose a command rule or a replacement revision for review.
#[derive(Debug, Facet)]
pub struct AgentRuleAddArgs {
    /// Stable rule ID. Omit to reuse a matching rule or generate an ID.
    #[facet(figue::named)]
    pub id: Option<AgentRuleId>,
    /// The registered command path. Quote command paths containing spaces.
    #[facet(figue::named)]
    pub command: String,
    /// Named argument to match. Pair each --arg with one --arg-value.
    #[facet(figue::named, default)]
    pub arg: Vec<String>,
    /// Exact expected value for the corresponding --arg.
    #[facet(figue::named, default)]
    pub arg_value: Vec<String>,
    /// Arguments to match by parsed value, excluding the command path. Use an empty string to match no arguments.
    #[facet(figue::named)]
    pub exact_arguments: Option<String>,
    /// The decision to apply when every condition matches (ask, permit, or deny).
    #[facet(figue::named)]
    pub action: AgentApprovalRule,
}

impl AgentRuleAddArgs {
    pub fn into_rule(self) -> Result<AgentCommandRule> {
        self.rule()
    }

    pub fn rule(&self) -> Result<AgentCommandRule> {
        if let Some(id) = &self.id {
            id.require_user_id()?;
        }
        let command = AgentShellCommand::resolve(&self.command)?;
        if let Some(arguments) = &self.exact_arguments {
            ensure!(
                self.arg.is_empty() && self.arg_value.is_empty(),
                "--exact-arguments cannot be combined with --arg or --arg-value",
            );
            let expression: CloudTerrastodonShellExpression =
                format!("{} {arguments}", command.name).parse()?;
            let stage = expression.single_stage()?;
            ensure!(
                stage.command == command.name,
                "exact arguments must invoke {}",
                command.name
            );
            return stage.exact_rule(self.action);
        }
        AgentCommandRule::new(&command.name, self.named_conditions()?, self.action)
    }

    fn named_conditions(&self) -> Result<BTreeMap<String, String>> {
        ensure!(
            self.arg.len() == self.arg_value.len(),
            "each --arg must have a corresponding --arg-value",
        );
        let mut arguments = BTreeMap::new();
        for (name, value) in self.arg.iter().zip(&self.arg_value) {
            ensure!(
                arguments.insert(name.clone(), value.clone()).is_none(),
                "argument {name} is specified more than once",
            );
        }
        Ok(arguments)
    }

    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        self.invoke_with_store(
            scope,
            &AgentApprovalStore::app_home(),
            ExecutionOrigin::User,
        )
    }

    pub(crate) fn invoke_with_store(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let rule = self.rule()?;
        let record = scope.with_deferral("saving an Agent Chat command rule proposal", |_| {
            store.propose_command_rule_as(self.id.as_ref(), rule, origin)
        })?;
        Ok(CliOutput::facet(record))
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<AgentCommandRule>,
    ) -> Result<&'static AgentShellCommand> {
        *rule_change = Some(self.rule()?);
        AgentShellCommand::for_args(self)
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        AgentRuleRecord::SHAPE
    }

    pub(crate) fn from_rule_line(line: &str) -> Result<Self> {
        let mut tokens = ShellTokenStream::new(line);
        for prefix in ["rule", "add"] {
            ensure!(
                matches!(tokens.next().transpose()?, Some(ShellToken::Literal(word)) if word == prefix),
                "expected a rule add line",
            );
        }
        let args = Self::saved_tokens(tokens)?;
        let config = figue::builder::<Self>()?
            .cli(|cli| cli.args(args).strict())
            .build();
        Ok(figue::Driver::new(config).run().into_result()?.value)
    }

    fn saved_tokens(tokens: ShellTokenStream<'_>) -> Result<Vec<String>> {
        tokens
            .map(|token| match token? {
                ShellToken::Literal(argument) | ShellToken::Array(argument) => Ok(argument),
                ShellToken::Splat(reference) => {
                    bail!("splat @{reference} requires a row block");
                }
                ShellToken::Block(body) => Ok(format!("{{{body}}}")),
                ShellToken::Pipe => {
                    bail!("a saved rule must describe one command");
                }
            })
            .collect()
    }

    pub(crate) fn into_saved_rule(self) -> Result<AgentCommandRule> {
        if let Some(id) = &self.id {
            id.require_user_id()?;
        }
        let conditions = self.named_conditions()?;
        ensure!(
            self.exact_arguments.is_none() || conditions.is_empty(),
            "exact arguments cannot be combined with named conditions"
        );
        let exact_arguments = self
            .exact_arguments
            .as_ref()
            .map(|text| Self::saved_tokens(ShellTokenStream::new(text)))
            .transpose()?;
        let rule =
            AgentCommandRule::from_saved(self.command, conditions, exact_arguments, self.action);
        Ok(rule.resolve().unwrap_or(rule))
    }

    #[cfg(test)]
    pub(crate) fn rule_line(rule: &AgentCommandRule) -> Result<String> {
        let args = Self {
            id: None,
            command: rule.command().to_owned(),
            arg: rule.arguments().keys().cloned().collect(),
            arg_value: rule.arguments().values().cloned().collect(),
            exact_arguments: rule.exact_arguments().map(|arguments| {
                arguments
                    .iter()
                    .map(|argument| ShellTokenStream::quote_argument(argument))
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            action: rule.action(),
        };
        let mut line = String::from("rule add");
        for argument in args.to_args()? {
            line.push(' ');
            line.push_str(&ShellTokenStream::quote_argument(
                &argument.to_string_lossy(),
            ));
        }
        Ok(line)
    }
}

cloud_terrastodon_registry::register_agent_command!(AgentRuleAddArgs, ask_by_default: true, effects = [Read, Write]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_typo_in_a_new_command_rule() {
        let args = AgentRuleAddArgs {
            id: None,
            command: "ecoh".to_owned(),
            arg: Vec::new(),
            arg_value: Vec::new(),
            exact_arguments: None,
            action: AgentApprovalRule::Deny,
        };
        assert!(
            args.rule()
                .unwrap_err()
                .to_string()
                .contains("unknown agent shell command \"ecoh\"")
        );
    }

    #[test]
    fn exact_arguments_cannot_redirect_a_rule_to_help() {
        let args = AgentRuleAddArgs {
            id: None,
            command: "agent rule add".to_owned(),
            arg: Vec::new(),
            arg_value: Vec::new(),
            exact_arguments: Some("--help".to_owned()),
            action: AgentApprovalRule::Allow,
        };
        let error = args.rule().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("exact arguments must invoke agent rule add")
        );
    }
}
