use crate::AgentShellCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::SelectCommand;
use crate::ShellVariables;
use crate::shell_row_operation::ShellRowOperation;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Associate each source item with the value produced by a row expression.
#[derive(Clone, Facet)]
pub struct MapCommand {
    #[facet(flatten)]
    pub selection: SelectCommand,

    /// Evaluate an expression over each mapped value while retaining the original keys.
    #[facet(figue::named, default)]
    pub values: bool,

    /// Publish in input order. By default, concurrent results follow completion order.
    #[facet(figue::named, default)]
    pub stable: bool,
}

impl PipelinePlanner for MapCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        self.selection.plan_projection(input, self.row_operation()?)
    }
}

cloud_terrastodon_registry::register_thing!(MapCommand);
crate::register_pipeline_planner!(MapCommand);

impl MapCommand {
    pub(crate) fn row_operation(&self) -> Result<ShellRowOperation> {
        if self.values {
            ensure!(
                self.selection.each.is_some(),
                "map --values requires a row expression in braces"
            );
            Ok(ShellRowOperation::MapValues {
                stable: self.stable,
            })
        } else {
            Ok(ShellRowOperation::Associate {
                stable: self.stable,
            })
        }
    }

    pub(crate) fn prepare(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.row_operation()?;
        self.selection
            .prepare_as(AgentShellCommand::for_args(self)?, executor)
    }

    pub(crate) async fn invoke(
        self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let operation = self.row_operation()?;
        self.selection
            .invoke_in(input, executor, variables, operation)
            .await
    }
}

cloud_terrastodon_registry::register_agent_command!(MapCommand, ask_by_default: false, effects = []);
