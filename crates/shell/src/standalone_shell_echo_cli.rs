use crate::AgentShellCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;

#[derive(Facet)]
pub struct StandaloneShellEchoArgs {
    /// Text to return. Omit to pass through the previous output.
    #[facet(figue::positional, default)]
    pub text: Vec<String>,
}

impl StandaloneShellEchoArgs {
    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(String::SHAPE)
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        let summary = if self.text.is_empty() {
            command.name.clone()
        } else {
            format!("{} {:?}", command.name, self.text.join(" "))
        };
        Ok((command, summary, false))
    }

    pub fn invoke(self, input: Option<CliOutput>) -> Result<CliOutput> {
        if self.text.is_empty()
            && let Some(input) = input
        {
            return Ok(input);
        }
        Ok(CliOutput::facet(self.text.join(" ")))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellEchoArgs, ask_by_default: false, effects = []);
