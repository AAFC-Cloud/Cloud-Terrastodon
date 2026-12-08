use super::AzureEntraGroupOwnerListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Operations on Entra group owners.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupOwnerArgs {
    #[facet(figue::subcommand)]
    pub command: AzureEntraGroupOwnerCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureEntraGroupOwnerCommand {
    /// List the direct owners of an Entra group.
    List(AzureEntraGroupOwnerListArgs),
}

impl AzureEntraGroupOwnerArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureEntraGroupOwnerCommand::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
