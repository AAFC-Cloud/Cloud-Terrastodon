use super::AzureResourceGroupBrowseArgs;
use super::AzureResourceGroupListArgs;
use super::AzureResourceGroupShowArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Manage Azure resource groups.
#[derive(Facet, Debug, Clone)]
pub struct AzureResourceGroupArgs {
    #[facet(figue::subcommand)]
    pub command: AzureResourceGroupCommand,
}

impl AzureResourceGroupArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Subcommands for managing Azure resource groups.
#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureResourceGroupCommand {
    /// List all Azure resource groups accessible to the account.
    List(AzureResourceGroupListArgs),
    /// Show a group by full resource ID.
    Show(AzureResourceGroupShowArgs),
    /// Browse Azure resource groups in an interactive manner.
    Browse(AzureResourceGroupBrowseArgs),
}

impl AzureResourceGroupCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            AzureResourceGroupCommand::Show(args) => Box::pin(args.invoke(executor)).await,
            AzureResourceGroupCommand::List(args) => args.invoke(executor).await,
            AzureResourceGroupCommand::Browse(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
