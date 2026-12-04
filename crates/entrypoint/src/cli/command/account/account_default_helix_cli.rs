use super::account_default_helix_clear_cli::AccountDefaultHelixClearArgs;
use super::account_default_helix_set_cli::AccountDefaultHelixSetArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Configure the default account assigned to a tracked BMC Helix server.
#[derive(Debug, Facet)]
pub struct AccountDefaultHelixArgs {
    #[facet(figue::subcommand)]
    pub command: AccountDefaultHelixCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountDefaultHelixCommand {
    Set(AccountDefaultHelixSetArgs),
    Clear(AccountDefaultHelixClearArgs),
}

impl AccountDefaultHelixArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        match self.command {
            AccountDefaultHelixCommand::Set(args) => args.invoke(cancellation).await,
            AccountDefaultHelixCommand::Clear(args) => args.invoke(cancellation).await,
        }
    }
}
