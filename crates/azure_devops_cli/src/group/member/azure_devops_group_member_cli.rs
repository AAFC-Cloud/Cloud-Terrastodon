use crate::group::member::list::AzureDevOpsGroupMemberListArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Project-scoped Azure DevOps group membership commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsGroupMemberArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsGroupMemberCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsGroupMemberCommand {
    /// List direct members of a project-scoped Azure DevOps group.
    List(AzureDevOpsGroupMemberListArgs),
}

impl AzureDevOpsGroupMemberArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsGroupMemberCommand::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
