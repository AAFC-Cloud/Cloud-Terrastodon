use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use jiff::ZonedDateTime;

#[derive(Facet)]
pub struct StandaloneShellTimeArgs {}

impl StandaloneShellTimeArgs {
    pub fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet(ZonedDateTime::now()))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellTimeArgs, configurable: true);
