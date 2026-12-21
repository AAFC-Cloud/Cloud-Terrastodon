use crate::AgentApprovalStore;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonShellExpression;
use crate::CommandProfileId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellRuleExpression;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Review how current rules apply to a command or pipeline without running it.
#[derive(Debug, Facet)]
pub struct AgentRuleTestArgs {
    /// Profile to test. Defaults to the current notebook, chat or workspace profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// Include this validated proposal without writing it to the rule catalog.
    #[facet(figue::named)]
    pub preview_rule: Option<ShellRuleExpression>,
    /// Pass command arguments after `--`, or pass a whole pipeline as one quoted argument.
    #[facet(figue::positional, figue::label = "COMMAND")]
    pub arguments: Vec<String>,
}

impl AgentRuleTestArgs {
    /// Render a shell command that tests the supplied expression as a single argument.
    pub fn test_expression_command(expression: &str) -> String {
        format!(
            "agent rule test -- {}",
            ShellTokenStream::quote_argument(expression)
        )
    }

    pub fn invoke(self) -> Result<CliOutput> {
        self.invoke_with_store(&AgentApprovalStore::app_home())
    }

    pub(crate) fn invoke_with_store(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        let expression = match self.arguments.as_slice() {
            [expression] => expression.parse()?,
            _ => CloudTerrastodonShellExpression::from_args(self.arguments)?,
        };
        let mut policy = store.load()?;
        if let Some(profile) = self.profile {
            policy.select_profile(&profile)?;
        }
        if let Some(proposal) = self.preview_rule {
            policy = policy.with_proposed_rule(proposal)?;
        }
        Ok(CliOutput::facet(expression.approval_evaluations(&policy)?))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<AgentShellStageEvaluation>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleTestArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRuleTestArgs, ask_by_default: false, effects = [Read]);
crate::register_shell_command_context!(
    AgentRuleTestArgs,
    ShellCommandContextRequirement::new::<AgentRuleTestArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement,
        ])
        .with_rule_management(true),
);
