use super::account_default_clear_cli::AccountDefaultClearArgs;
use super::account_default_helix_cli::AccountDefaultHelixArgs;
use super::account_default_list_cli::AccountDefaultListArgs;
use super::account_default_set_cli::AccountDefaultSetArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
/// Inspect or configure explicit account defaults within tenant or service namespaces.
#[derive(Debug, Facet)]
pub struct AccountDefaultArgs {
    #[facet(figue::subcommand)]
    pub command: AccountDefaultCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountDefaultCommand {
    List(AccountDefaultListArgs),
    Set(AccountDefaultSetArgs),
    Clear(AccountDefaultClearArgs),
    Helix(AccountDefaultHelixArgs),
}
impl AccountDefaultArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountDefaultCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AccountDefaultCommand::Set(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
            AccountDefaultCommand::Clear(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
            AccountDefaultCommand::Helix(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
        }
    }
}
