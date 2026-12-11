use crate::organization::group::list::AzureDevOpsOrganizationGroupListArgs;
use crate::organization::group::member::AzureDevOpsOrganizationGroupMemberArgs;
use crate::organization::group::show::AzureDevOpsOrganizationGroupShowArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Organization-scoped Azure DevOps Graph group commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationGroupArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsOrganizationGroupCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsOrganizationGroupCommand {
    /// List Azure DevOps Graph groups across the organization (including Project Collection Administrators).
    List(AzureDevOpsOrganizationGroupListArgs),
    /// Show details for a single organization-scoped Azure DevOps group.
    Show(AzureDevOpsOrganizationGroupShowArgs),
    /// Organization-scoped group membership commands.
    Member(AzureDevOpsOrganizationGroupMemberArgs),
}

impl AzureDevOpsOrganizationGroupArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsOrganizationGroupCommand::List(args) => {
                Box::pin(args.invoke(executor)).await
            }
            AzureDevOpsOrganizationGroupCommand::Show(args) => {
                Box::pin(args.invoke(executor)).await
            }
            AzureDevOpsOrganizationGroupCommand::Member(args) => {
                Box::pin(args.invoke(executor)).await
            }
        }
    }
}
