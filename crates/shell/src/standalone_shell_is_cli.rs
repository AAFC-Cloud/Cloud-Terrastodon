use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

#[derive(Facet)]
pub struct StandaloneShellIsArgs {
    /// The JSON value to compare with the previous result.
    #[facet(figue::positional)]
    pub expected: String,
}

impl StandaloneShellIsArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.expected_value()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    fn expected_value(&self) -> Result<Value> {
        facet_json::from_str(&self.expected).wrap_err("reading the expected JSON value for is")
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("is requires output from a previous command"))?;
        let expected = self.expected_value()?;
        input.project_facet(|actual| {
            scope.bail_if_cancelled()?;
            Ok(peek_to_value(actual)? == expected)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellIsArgs, ask_by_default: false, effects = []);
