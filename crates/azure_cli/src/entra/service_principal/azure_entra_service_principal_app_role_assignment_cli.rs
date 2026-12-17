use super::AzureEntraServicePrincipalAppRoleAssignmentAddArgs;
use super::AzureEntraServicePrincipalAppRoleAssignmentListArgs;
use super::AzureEntraServicePrincipalAppRoleAssignmentRemoveArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Manage app-only permissions granted to a client service principal.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraServicePrincipalAppRoleAssignmentArgs {
    #[facet(figue::subcommand)]
    pub command: AzureEntraServicePrincipalAppRoleAssignmentCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureEntraServicePrincipalAppRoleAssignmentCommand {
    /// List outbound application permissions.
    List(AzureEntraServicePrincipalAppRoleAssignmentListArgs),
    /// Grant an app role exposed by a resource service principal.
    Add(AzureEntraServicePrincipalAppRoleAssignmentAddArgs),
    /// Revoke one assignment from the client service principal.
    Remove(AzureEntraServicePrincipalAppRoleAssignmentRemoveArgs),
}

impl AzureEntraServicePrincipalAppRoleAssignmentArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

impl AzureEntraServicePrincipalAppRoleAssignmentCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke(executor)).await,
            Self::Add(args) => Box::pin(args.invoke(executor)).await,
            Self::Remove(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
