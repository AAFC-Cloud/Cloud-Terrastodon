use super::account_session_show_helix_cli::AccountSessionShowHelixArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Show a locally recorded session for the selected service.
#[derive(Debug, Facet)]
pub struct AccountSessionShowArgs {
    #[facet(figue::subcommand)]
    pub command: AccountSessionShowCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountSessionShowCommand {
    Helix(AccountSessionShowHelixArgs),
}

impl AccountSessionShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountSessionShowCommand::Helix(args) => args.invoke(executor).await,
        }
    }
}
