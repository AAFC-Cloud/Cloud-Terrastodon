use crate::AgentShellCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use jiff::ZonedDateTime;

#[derive(Facet)]
pub struct StandaloneShellTimeArgs {}

impl StandaloneShellTimeArgs {
    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(ZonedDateTime::SHAPE)
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(ZonedDateTime::now()))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellTimeArgs, ask_by_default: false, effects = [Read]);
