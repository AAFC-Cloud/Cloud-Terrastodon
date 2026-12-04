use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use facet::Facet;
pub mod azure_entra_group_member_add_cli;
pub mod azure_entra_group_member_list_cli;
pub mod azure_entra_group_member_remove_cli;

pub use azure_entra_group_member_add_cli::AzureEntraGroupMemberAddArgs;
pub use azure_entra_group_member_list_cli::AzureEntraGroupMemberListArgs;
pub use azure_entra_group_member_remove_cli::AzureEntraGroupMemberRemoveArgs;
use eyre::Result;

/// Group member operations (add/remove)
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupMemberArgs {
    #[facet(figue::subcommand)]
    pub command: AzureEntraGroupMemberCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureEntraGroupMemberCommand {
    /// Add a member to a group.
    Add(AzureEntraGroupMemberAddArgs),
    /// List the members of a group.
    List(AzureEntraGroupMemberListArgs),
    /// Remove a member from a group.
    Remove(AzureEntraGroupMemberRemoveArgs),
}

impl AzureEntraGroupMemberArgs {
    pub(crate) fn shell_command(&mut self) -> Option<&mut dyn AzureShellCommand> {
        match &mut self.command {
            AzureEntraGroupMemberCommand::List(args) => Some(args),
            _ => None,
        }
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureEntraGroupMemberCommand::Add(a) => Box::pin(a.invoke(executor)).await,
            AzureEntraGroupMemberCommand::List(a) => Box::pin(a.invoke(executor)).await,
            AzureEntraGroupMemberCommand::Remove(a) => Box::pin(a.invoke(executor)).await,
        }
    }
}
use crate::AzureShellCommand;
