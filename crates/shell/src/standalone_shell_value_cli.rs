use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet_value::Value;

/// Use a JSON literal as pipeline input. A bare JSON array is shorthand for this command.
#[derive(Facet)]
pub struct StandaloneShellValueArgs {
    #[facet(figue::positional)]
    pub json: String,
}

impl StandaloneShellValueArgs {
    fn parse(&self) -> Result<Value> {
        facet_json::from_str(&self.json).wrap_err("reading a JSON literal")
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.parse()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.parse()?))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellValueArgs, ask_by_default: false, effects = []);
