use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AccountLoginAzureArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Request interactive sign-in for a registered account.
#[derive(Facet)]
pub struct StandaloneShellAccountLoginArgs {
    #[facet(figue::subcommand)]
    pub command: StandaloneShellAccountLoginCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum StandaloneShellAccountLoginCommand {
    /// Sign in to a registered Entra account using an explicit source.
    Azure(AccountLoginAzureArgs),
}

impl StandaloneShellAccountLoginArgs {
    pub(crate) fn azure(&self) -> &AccountLoginAzureArgs {
        match &self.command {
            StandaloneShellAccountLoginCommand::Azure(args) => args,
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self.azure())?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            StandaloneShellAccountLoginCommand::Azure(args) => args.invoke(executor).await,
        }
    }
}
