use super::account_session_list_cli::AccountSessionListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect locally recorded account sign-in states.
#[derive(Debug, Facet)]
pub struct AccountSessionArgs {
    #[facet(figue::subcommand)]
    pub command: AccountSessionCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountSessionCommand {
    List(AccountSessionListArgs),
}

impl AccountSessionArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountSessionCommand::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
