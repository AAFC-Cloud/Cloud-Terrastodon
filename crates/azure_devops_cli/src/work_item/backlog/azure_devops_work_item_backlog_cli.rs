use super::items::AzureDevOpsWorkItemBacklogItemsArgs;
use super::list::AzureDevOpsWorkItemBacklogListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect work items through a team's backlogs.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemBacklogArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsWorkItemBacklogCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureDevOpsWorkItemBacklogCommand {
    /// List the team's backlog levels.
    List(AzureDevOpsWorkItemBacklogListArgs),
    /// List the work items returned for one backlog level.
    Items(AzureDevOpsWorkItemBacklogItemsArgs),
}

impl AzureDevOpsWorkItemBacklogArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsWorkItemBacklogCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsWorkItemBacklogCommand::Items(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
