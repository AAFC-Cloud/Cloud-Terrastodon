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
    pub fn invoke(self, input: Option<CliOutput>) -> Result<CliOutput> {
        if self.text.is_empty()
            && let Some(input) = input
        {
            return Ok(input);
        }
        Ok(CliOutput::facet(self.text.join(" ")))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellEchoArgs, configurable: true);
