use super::AzureDevOpsOrganizationAddArgs;
use super::AzureDevOpsOrganizationListArgs;
use super::AzureDevOpsOrganizationRemoveArgs;
use super::AzureDevOpsOrganizationShowArgs;
use super::group::AzureDevOpsOrganizationGroupArgs;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Manage tracked Azure DevOps organizations and inspect organization-scoped resources.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsOrganizationCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureDevOpsOrganizationCommand {
    /// List organizations tracked on this device.
    List(AzureDevOpsOrganizationListArgs),
    /// Track an organization or replace its tenant association.
    Add(AzureDevOpsOrganizationAddArgs),
    /// Show an organization's local registration.
    Show(AzureDevOpsOrganizationShowArgs),
    /// Remove an organization's local registration.
    Remove(AzureDevOpsOrganizationRemoveArgs),
    /// Organization-scoped Graph group commands (including collection-level groups such as Project Collection Administrators).
    Group(AzureDevOpsOrganizationGroupArgs),
}

impl AzureDevOpsOrganizationArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AzureDevOpsOrganizationCommand::List(args) => args.invoke(executor).await,
            AzureDevOpsOrganizationCommand::Add(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
            AzureDevOpsOrganizationCommand::Show(args) => Box::pin(args.invoke(executor)).await,
            AzureDevOpsOrganizationCommand::Remove(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
            AzureDevOpsOrganizationCommand::Group(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
