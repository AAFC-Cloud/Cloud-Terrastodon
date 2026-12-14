use crate::AgentShellCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::result_projection::ResultProjection;
use eyre::Result;
use facet::Facet;

/// Extract one successful layer and stop this consumer on Err or None.
#[derive(Clone, Facet)]
pub struct TryCommand {}

impl TryCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }
}

impl PipelinePlanner for TryCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ResultProjection::Try.plan(input)
    }
}

cloud_terrastodon_registry::register_thing!(TryCommand);
crate::register_pipeline_planner!(TryCommand);
cloud_terrastodon_registry::register_agent_command!(TryCommand, ask_by_default: false, effects = []);
