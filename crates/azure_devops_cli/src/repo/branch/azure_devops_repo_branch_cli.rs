use super::AzureDevOpsRepoBranchListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Azure Repos branch commands.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsRepoBranchArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsRepoBranchCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureDevOpsRepoBranchCommand {
    /// List repository branches.
    List(AzureDevOpsRepoBranchListArgs),
}

impl AzureDevOpsRepoBranchArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsRepoBranchCommand::List(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
