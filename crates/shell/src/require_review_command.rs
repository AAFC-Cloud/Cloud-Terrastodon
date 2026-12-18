use crate::AgentShellCommand;
use crate::RuleEvaluationContext;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Report;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;

/// Require an answer for this occurrence even when a standing permit matches.
#[derive(Debug, Clone, Facet)]
pub struct RequireReviewCommand {}

impl RequireReviewCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke_in_rule_context(
        &self,
        context: &RuleEvaluationContext,
    ) -> Result<CliOutput> {
        context.require_review()?;
        Ok(CliOutput::none())
    }
}

impl Operation for RequireReviewCommand {
    type Subspace = SingleActionSubspace;
    type Output = ();
    type Error = Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[])
    }

    fn validate(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async {
            bail!("require-review requires the rule-evaluation context");
        })
    }
}

cloud_terrastodon_registry::register_thing!(RequireReviewCommand);
cloud_terrastodon_registry::register_agent_command!(
    RequireReviewCommand,
    ask_by_default: false,
    effects = [],
);
crate::register_shell_command_context!(
    RequireReviewCommand,
    ShellCommandContextRequirement::new::<RequireReviewCommand>()
        .with_required_contexts(&[ShellContextKind::RuleEvaluation])
        .with_local_rule_evaluation(true),
);
