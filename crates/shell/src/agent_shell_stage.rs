use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentCommandRule;
use crate::AgentInvocationArguments;
use crate::AgentShellCommand;
use crate::AgentShellStageEvaluation;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;

/// The command and explicit arguments considered at a pipeline's approval boundary.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct AgentShellStage {
    pub command: String,
    pub invocation: String,
    pub arguments: BTreeMap<String, String>,
    #[facet(skip)]
    pub explicit_arguments: Option<AgentInvocationArguments>,
    /// The arguments pinned to the identity selected during preparation.
    #[facet(skip)]
    pub pinned_arguments: Option<(Vec<String>, Option<AgentInvocationArguments>)>,
    /// Type inspection can use a stage's output shape without invoking it.
    pub will_execute: bool,
    #[facet(skip, opaque, default)]
    pub(crate) invocation_plan: Option<InvocationPlan>,
    pub notes: Vec<String>,
    #[facet(skip, opaque, default)]
    pub resolved_scope: Option<ResolvedAuthenticationScope>,
    /// Review this stage once its concrete arguments have been bound.
    #[facet(default)]
    pub needs_pipeline_input: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub rule_change: Option<AgentCommandRule>,
}

impl AgentShellStage {
    /// Only executing commands declared to read service data qualify for a read grant.
    pub fn read_scope(&self) -> Result<Option<&ResolvedAuthenticationScope>> {
        let command = AgentShellCommand::resolve(&self.command)?;
        let is_read_only = self.is_read_only()?;
        Ok(self.resolved_scope.as_ref().filter(|_| {
            self.will_execute && is_read_only && command.registration.effects().next().is_some()
        }))
    }

    pub(crate) fn is_read_only(&self) -> Result<bool> {
        if !self.will_execute {
            return Ok(true);
        }
        if let Some(plan) = &self.invocation_plan {
            return Ok(plan.is_read_only());
        }
        Ok(AgentShellCommand::resolve(&self.command)?.is_read_only())
    }

    pub(crate) fn require_effect_free_inspection(&self) -> Result<()> {
        let command = AgentShellCommand::resolve(&self.command)?;
        ensure!(
            command.registration.effects().next().is_none()
                && !self
                    .invocation_plan
                    .as_ref()
                    .is_some_and(InvocationPlan::has_effects),
            "{} declares effects and cannot replace a pipeline with a metadata inspection",
            self.command,
        );
        Ok(())
    }

    pub(crate) fn show_invocation_plan(&mut self) {
        fn describe(plan: &InvocationPlan, path: &str, notes: &mut Vec<String>) {
            if !plan.direct_effects().is_empty() {
                notes.push(format!("{path} · {:?}", plan.direct_effects()));
            }
            for child in plan.children() {
                let name = child
                    .operation()
                    .rsplit("::")
                    .next()
                    .unwrap_or(child.operation());
                describe(child, &format!("{path} → {name}"), notes);
            }
        }
        if let Some(plan) = &self.invocation_plan {
            describe(plan, &self.command, &mut self.notes);
        }
    }

    /// Enforce read-only admission independently of saved approval rules.
    pub(crate) fn require_read_only(&self) -> Result<()> {
        ensure!(
            self.is_read_only()?,
            "{} is unavailable in read-only mode",
            self.command
        );
        Ok(())
    }

    /// Permit this command when its explicitly supplied argument values match exactly.
    pub fn exact_permit_rule(&self) -> Result<AgentCommandRule> {
        self.exact_rule(AgentApprovalRule::Allow)
    }

    pub(crate) fn exact_rule(&self, action: AgentApprovalRule) -> Result<AgentCommandRule> {
        let command = AgentShellCommand::resolve(&self.command)?;
        let (tokens, arguments) = match &self.pinned_arguments {
            Some((tokens, arguments)) => (tokens.clone(), arguments.clone()),
            None => (
                self.invocation_arguments(command)?,
                self.explicit_arguments.clone(),
            ),
        };
        AgentCommandRule::new_exact(command, tokens, arguments, action)
    }

    pub(crate) fn pin_exact_arguments_from(&mut self, stage: &Self) -> Result<()> {
        ensure!(
            self.command == stage.command,
            "resolved arguments changed the shell command"
        );
        let command = AgentShellCommand::resolve(&self.command)?;
        self.pinned_arguments = Some((
            stage.invocation_arguments(command)?,
            stage.explicit_arguments.clone(),
        ));
        Ok(())
    }

    pub(crate) fn matches_exact_arguments(
        &self,
        command: &AgentShellCommand,
        expected_tokens: &[String],
        expected_arguments: Option<&AgentInvocationArguments>,
    ) -> bool {
        let pinned_arguments = self.pinned_arguments.as_ref();
        let pinned_values = pinned_arguments.and_then(|(_, values)| values.as_ref());
        if let Some(expected) = expected_arguments
            && (self.explicit_arguments.is_some() || pinned_values.is_some())
        {
            return self.explicit_arguments.as_ref() == Some(expected)
                || pinned_values == Some(expected);
        }
        pinned_arguments.is_some_and(|(tokens, _)| tokens == expected_tokens)
            || self
                .invocation_arguments(command)
                .is_ok_and(|tokens| tokens == expected_tokens)
    }

    pub fn evaluate(&self, policy: &AgentApprovalPolicy) -> Result<AgentShellStageEvaluation> {
        let command = AgentShellCommand::resolve(&self.command)?;
        Ok(AgentShellStageEvaluation {
            evaluation: policy.evaluate_invocation(command, &self.arguments, Some(self)),
            stage: self.clone(),
        })
    }

    fn invocation_arguments(&self, command: &AgentShellCommand) -> Result<Vec<String>> {
        let mut tokens = ShellTokenStream::new(&self.invocation)
            .map(|token| match token? {
                ShellToken::Literal(argument) | ShellToken::Array(argument) => Ok(argument),
                ShellToken::Splat(reference) => {
                    bail!("splat @{reference} requires a row block");
                }
                ShellToken::Block(body) => Ok(format!("{{{body}}}")),
                ShellToken::Pipe => {
                    bail!("an agent shell stage must contain one command");
                }
            })
            .collect::<Result<Vec<_>>>()?;
        let command_length = std::iter::once(&command.name)
            .chain(&command.aliases)
            .filter_map(|name| {
                let words = name.split_whitespace();
                let length = words.clone().count();
                tokens
                    .get(..length)?
                    .iter()
                    .map(String::as_str)
                    .eq(words)
                    .then_some(length)
            })
            .max()
            .ok_or_else(|| {
                eyre::eyre!(
                    "invocation {:?} does not match {}",
                    self.invocation,
                    command.name
                )
            })?;
        Ok(tokens.split_off(command_length))
    }
}
