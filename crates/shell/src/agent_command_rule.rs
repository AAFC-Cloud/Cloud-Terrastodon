use crate::AgentApprovalRule;
use crate::AgentInvocationArguments;
use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;

/// A decision for a registered command scoped to named conditions or exact argument values.
#[derive(Debug, Clone, Facet)]
pub struct AgentCommandRule {
    // Constructors establish either named conditions or exact arguments for a canonical command.
    command: String,
    arguments: BTreeMap<String, String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    exact_arguments: Option<Vec<String>>,
    // Rebuilt from the saved token representation when loading a rule.
    #[facet(skip)]
    exact_values: Option<AgentInvocationArguments>,
    action: AgentApprovalRule,
}

impl PartialEq for AgentCommandRule {
    fn eq(&self, other: &Self) -> bool {
        // Parsed values are rebuilt locally for matching, so a round trip of the
        // saved rule should compare equal even when this cache is empty.
        self.command == other.command
            && self.arguments == other.arguments
            && self.exact_arguments == other.exact_arguments
            && self.action == other.action
    }
}

impl Eq for AgentCommandRule {}

impl AgentCommandRule {
    pub fn new(
        command: &str,
        arguments: BTreeMap<String, String>,
        action: AgentApprovalRule,
    ) -> Result<Self> {
        let command = AgentShellCommand::resolve(command)?;
        let mut conditions = BTreeMap::new();
        for (flag, value) in arguments {
            let name = flag.strip_prefix("--").unwrap_or(&flag);
            ensure!(
                command.argument_names().any(|argument| argument == name),
                "{} has no named argument --{name}",
                command.name,
            );
            ensure!(
                !value.contains(['\r', '\n']),
                "a rule's expected value for --{name} must fit on one line",
            );
            ensure!(
                conditions.insert(name.to_owned(), value).is_none(),
                "argument --{name} is specified more than once",
            );
        }
        Ok(Self {
            command: command.name.clone(),
            arguments: conditions,
            exact_arguments: None,
            exact_values: None,
            action,
        })
    }

    pub(crate) fn new_exact(
        command: &AgentShellCommand,
        exact_arguments: Vec<String>,
        exact_values: Option<AgentInvocationArguments>,
        action: AgentApprovalRule,
    ) -> Result<Self> {
        ensure!(
            exact_arguments
                .iter()
                .all(|argument| !argument.contains(['\r', '\n'])),
            "exact rule arguments must fit on one line",
        );
        Ok(Self {
            command: command.name.clone(),
            arguments: BTreeMap::new(),
            exact_arguments: Some(exact_arguments),
            exact_values,
            action,
        })
    }

    /// Retain a legacy rule's selector even when it cannot bind to the current CLI.
    pub(crate) fn from_saved(
        command: String,
        arguments: BTreeMap<String, String>,
        exact_arguments: Option<Vec<String>>,
        action: AgentApprovalRule,
    ) -> Self {
        Self {
            command,
            arguments,
            exact_arguments,
            exact_values: None,
            action,
        }
    }

    pub(crate) fn resolve(&self) -> Result<Self> {
        let Some(arguments) = &self.exact_arguments else {
            return Self::new(&self.command, self.arguments.clone(), self.action);
        };
        let command = AgentShellCommand::resolve(&self.command)?;
        let tokens = command
            .name
            .split_whitespace()
            .map(str::to_owned)
            .chain(arguments.iter().cloned())
            .collect();
        let parsed = CloudTerrastodonShellExpression::parse_command(tokens, 1)?;
        let stage = parsed.approval()?;
        ensure!(
            stage.command == command.name,
            "exact arguments must invoke {}",
            command.name
        );
        stage.exact_rule(self.action)
    }

    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn arguments(&self) -> &BTreeMap<String, String> {
        &self.arguments
    }

    /// The saved token representation of exact arguments, excluding the command path.
    pub fn exact_arguments(&self) -> Option<&[String]> {
        self.exact_arguments.as_deref()
    }

    pub fn action(&self) -> AgentApprovalRule {
        self.action
    }

    pub(crate) fn matches_arguments(
        &self,
        command: &AgentShellCommand,
        arguments: &BTreeMap<String, String>,
        stage: Option<&AgentShellStage>,
    ) -> bool {
        if let Some(expected) = self.exact_arguments() {
            return stage.is_some_and(|stage| {
                stage.matches_exact_arguments(command, expected, self.exact_values.as_ref())
            });
        }
        self.arguments
            .iter()
            .all(|(name, expected)| arguments.get(name) == Some(expected))
    }

    pub(crate) fn matches_pattern(&self, other: &Self) -> bool {
        self.command == other.command
            && self.arguments == other.arguments
            && match (&self.exact_values, &other.exact_values) {
                (Some(left), Some(right)) => left == right,
                _ => self.exact_arguments == other.exact_arguments,
            }
    }
}
