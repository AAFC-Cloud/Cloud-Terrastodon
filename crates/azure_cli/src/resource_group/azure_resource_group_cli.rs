use super::AzureResourceGroupBrowseArgs;
use super::AzureResourceGroupListArgs;
use crate::AzureShellCommand;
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

    pub(crate) fn shell_command(&mut self) -> Option<&mut dyn AzureShellCommand> {
        match &mut self.command {
            AzureResourceGroupCommand::List(args) => Some(args),
            AzureResourceGroupCommand::Browse(_) => None,
        }
    }
}

/// Subcommands for managing Azure resource groups.
#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureResourceGroupCommand {
    /// List all Azure resource groups accessible to the account.
    List(AzureResourceGroupListArgs),
    /// Browse Azure resource groups in an interactive manner.
    Browse(AzureResourceGroupBrowseArgs),
}

impl AzureResourceGroupCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            AzureResourceGroupCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AzureResourceGroupCommand::Browse(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
