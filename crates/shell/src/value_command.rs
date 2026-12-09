use crate::AgentShellCommand;
use crate::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet_value::Value;

/// Use a JSON literal as pipeline input. A bare JSON number or array is shorthand for this command.
#[derive(Clone, Facet)]
pub struct ValueCommand {
    #[facet(figue::positional)]
    pub json: String,
}

impl ValueCommand {
    pub(crate) fn is_number_literal(json: &str) -> bool {
        json.starts_with(|c: char| c.is_ascii_digit() || c == '-')
            && facet_json::from_str::<Value>(json).is_ok_and(|value| value.as_number().is_some())
    }

    fn parse(&self) -> Result<Value> {
        facet_json::from_str(&self.json).wrap_err("reading a JSON literal")
    }

    fn output(&self) -> Result<CliOutput> {
        let value = self.parse()?;
        let Some(number) = value.as_number() else {
            return Ok(CliOutput::facet(value));
        };
        if number.is_float() {
            Ok(CliOutput::facet(number.to_f64_lossy()))
        } else if let Some(number) = number.to_i64() {
            Ok(CliOutput::facet(number))
        } else if let Some(number) = number.to_u64() {
            Ok(CliOutput::facet(number))
        } else if let Some(number) = number.to_u128() {
            Ok(CliOutput::facet(number))
        } else if let Some(number) = number.to_i128() {
            Ok(CliOutput::facet(number))
        } else {
            Ok(CliOutput::facet(value))
        }
    }

    pub(crate) fn static_output_shape(&self) -> Result<Option<ShellPipelineShape>> {
        Ok(ShellPipelineShape::from_output(&self.output()?))
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.parse()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(self) -> Result<CliOutput> {
        self.output()
    }
}

cloud_terrastodon_registry::register_agent_command!(ValueCommand, ask_by_default: false, effects = []);
