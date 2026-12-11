use crate::group::AzureDevOpsGroupArgs;
use crate::project::dump::AzureDevOpsProjectDumpArgs;
use crate::project::list::AzureDevOpsProjectListArgs;
use crate::project::member::AzureDevOpsProjectMemberArgs;
use crate::project::show::AzureDevOpsProjectShowArgs;
use crate::team::AzureDevOpsTeamArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Azure DevOps project-related commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsProjectArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsProjectCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsProjectCommand {
    /// List Azure DevOps projects in the organization.
    List(AzureDevOpsProjectListArgs),
    /// Show details for a single Azure DevOps project by id or name.
    Show(AzureDevOpsProjectShowArgs),
    /// Dump details for a single Azure DevOps project by id or name.
    Dump(AzureDevOpsProjectDumpArgs),
    /// Project member operations.
    Member(AzureDevOpsProjectMemberArgs),
    /// Project-scoped Graph group commands.
    Group(AzureDevOpsGroupArgs),
    /// Project-scoped team commands.
    Team(AzureDevOpsTeamArgs),
}

impl AzureDevOpsProjectArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsProjectCommand::List(args) => args.invoke(executor).await,
            AzureDevOpsProjectCommand::Show(args) => args.invoke(executor).await,
            AzureDevOpsProjectCommand::Dump(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsProjectCommand::Member(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsProjectCommand::Group(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsProjectCommand::Team(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
