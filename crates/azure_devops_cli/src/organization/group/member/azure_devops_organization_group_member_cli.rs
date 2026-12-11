use crate::organization::group::member::list::AzureDevOpsOrganizationGroupMemberListArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Organization-scoped Azure DevOps group membership commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationGroupMemberArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsOrganizationGroupMemberCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsOrganizationGroupMemberCommand {
    /// List direct members of an organization-scoped Azure DevOps group.
    List(AzureDevOpsOrganizationGroupMemberListArgs),
}

impl AzureDevOpsOrganizationGroupMemberArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsOrganizationGroupMemberCommand::List(args) => {
                Box::pin(args.invoke(executor)).await
            }
        }
    }
}
