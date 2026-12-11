use crate::group::list::AzureDevOpsGroupListArgs;
use crate::group::member::AzureDevOpsGroupMemberArgs;
use crate::group::show::AzureDevOpsGroupShowArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Project-scoped Azure DevOps Graph group commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsGroupArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsGroupCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsGroupCommand {
    /// List Azure DevOps groups in the project.
    List(AzureDevOpsGroupListArgs),
    /// Show details for a single project-scoped Azure DevOps group.
    Show(AzureDevOpsGroupShowArgs),
    /// Project-scoped group membership commands.
    Member(AzureDevOpsGroupMemberArgs),
}

impl AzureDevOpsGroupArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsGroupCommand::List(args) => args.invoke(executor).await,
            AzureDevOpsGroupCommand::Show(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsGroupCommand::Member(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
