use crate::AgentApprovalRule;
use crate::AgentApprovalStore;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::CommandProfileId;
use crate::RuleTarget;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellRuleExpression;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Propose a `ct` shell authorization rule or replacement revision for human review.
#[derive(Debug, Facet)]
pub struct AgentRuleAddArgs {
    /// Rule profile to edit. Omit for the active profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// Apply to execute, disclose or both. Defaults to execution only.
    #[facet(figue::named, default)]
    pub target: RuleTarget,
    /// Stable user rule ID. Omit to reuse a matching rule or generate an ID.
    #[facet(figue::named)]
    pub id: Option<AgentRuleId>,
    /// Constrained `ct` shell rule expression evaluated against `$request`.
    #[facet(figue::named)]
    pub expression: Option<ShellRuleExpression>,
    /// Optional human-readable description for this rule.
    #[facet(figue::named)]
    pub description: Option<String>,
    /// Registered command path when compiling a shorthand rule instead of supplying `--expression`.
    #[facet(figue::named)]
    pub command: Option<String>,
    /// Exact command arguments (excluding the command path) to match by canonical Facet value.
    #[facet(figue::named)]
    pub exact_arguments: Option<String>,
    /// Decision to emit for a shorthand `--command` rule (`permit`, `deny`, or `ask`).
    #[facet(figue::named)]
    pub action: Option<AgentApprovalRule>,
}

impl AgentRuleAddArgs {
    /// Resolve and statically validate the `ct` shell rule expression proposed by these arguments.
    pub fn into_shell_rule(self) -> Result<ShellRuleExpression> {
        self.shell_rule()
    }

    pub fn shell_rule(&self) -> Result<ShellRuleExpression> {
        if let Some(id) = &self.id {
            id.require_user_id()?;
        }
        if let Some(expression) = &self.expression {
            ensure!(
                self.command.is_none() && self.exact_arguments.is_none() && self.action.is_none(),
                "--expression cannot be combined with --command, --exact-arguments, or --action"
            );
            return Ok(expression.clone());
        }
        let command_name = self
            .command
            .as_deref()
            .ok_or_else(|| eyre::eyre!("provide either --expression or --command with --action"))?;
        let action = self
            .action
            .ok_or_else(|| eyre::eyre!("--command requires --action (permit, deny, or ask)"))?;
        let command = AgentShellCommand::resolve(command_name)?;
        if let Some(arguments) = &self.exact_arguments {
            let expression: CloudTerrastodonShellExpression =
                format!("{} {arguments}", command.name).parse()?;
            let stage = expression.single_stage()?;
            ensure!(
                stage.command == command.name,
                "exact arguments must invoke {}",
                command.name
            );
            return stage.exact_shell_rule(action);
        }
        let operation = canonical_operation_name(command.registration.shape);
        ShellRuleExpression::for_operation_decision(&operation, None, action)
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
        _origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let expression = self.shell_rule()?;
        let record = scope.with_deferral("saving an Agent Chat shell rule proposal", |_| {
            store.propose_rule(
                &self.profile.unwrap_or_default(),
                self.id.as_ref(),
                self.target,
                expression,
                self.description,
            )
        })?;
        Ok(CliOutput::facet(record))
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<&'static AgentShellCommand> {
        *rule_change = Some(self.shell_rule()?);
        AgentShellCommand::for_args(self)
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        AgentRuleRecord::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleAddArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRuleAddArgs, ask_by_default: true, effects = [Read, Write]);
crate::register_shell_command_context!(
    AgentRuleAddArgs,
    ShellCommandContextRequirement::new::<AgentRuleAddArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement,
        ])
        .with_rule_management(true)
        .with_writes_approval_rules(true)
        .with_requires_interactive_approval(true)
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_typo_in_a_shorthand_rule() {
        let args = AgentRuleAddArgs {
            profile: None,
            target: RuleTarget::Execute,
            id: None,
            expression: None,
            description: None,
            command: Some("ecoh".to_owned()),
            exact_arguments: None,
            action: Some(AgentApprovalRule::Deny),
        };
        assert!(
            args.shell_rule()
                .unwrap_err()
                .to_string()
                .contains("unknown agent shell command \"ecoh\"")
        );
    }

    #[test]
    fn exact_arguments_cannot_redirect_a_rule_to_help() {
        let args = AgentRuleAddArgs {
            profile: None,
            target: RuleTarget::Execute,
            id: None,
            expression: None,
            description: None,
            command: Some("agent rule add".to_owned()),
            exact_arguments: Some("--help".to_owned()),
            action: Some(AgentApprovalRule::Allow),
        };
        let error = args.shell_rule().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("exact arguments must invoke agent rule add")
        );
    }
}
