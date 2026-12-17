use super::AzureEntraServicePrincipalApiPermissionCatalogueArgs;
use super::AzureEntraServicePrincipalAppRoleAssignmentArgs;
use super::AzureEntraServicePrincipalAppRoleCatalogueArgs;
use super::AzureEntraServicePrincipalDelegatedGrantsArgs;
use super::AzureEntraSpBrowseArgs;
use super::AzureEntraSpListArgs;
use super::AzureEntraSpShowArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Service principal-related Entra (Azure AD) commands.
#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureEntraSpCommand {
    /// List service principals.
    List(AzureEntraSpListArgs),
    /// Show a service principal by object id, app id, display name, or SPN.
    Show(AzureEntraSpShowArgs),
    /// Browse service principals interactively.
    Browse(AzureEntraSpBrowseArgs),
    /// List, grant, or revoke app-only permissions for a service principal.
    #[facet(figue::alias = "app-role-assignments")]
    AppRoleAssignment(AzureEntraServicePrincipalAppRoleAssignmentArgs),
    /// Show the application roles exposed by a service principal.
    AppRoleCatalogue(AzureEntraServicePrincipalAppRoleCatalogueArgs),
    /// List OAuth2 delegated permissions granted to a service principal.
    DelegatedGrants(AzureEntraServicePrincipalDelegatedGrantsArgs),
    /// Show the roles and delegated scopes exposed by a service principal.
    ApiPermissionCatalogue(AzureEntraServicePrincipalApiPermissionCatalogueArgs),
}

impl AzureEntraSpCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            AzureEntraSpCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AzureEntraSpCommand::Show(args) => Box::pin(args.invoke(executor)).await,
            AzureEntraSpCommand::Browse(args) => Box::pin(args.invoke(executor)).await,
            AzureEntraSpCommand::AppRoleAssignment(args) => Box::pin(args.invoke(executor)).await,
            AzureEntraSpCommand::AppRoleCatalogue(args) => Box::pin(args.invoke(executor)).await,
            AzureEntraSpCommand::DelegatedGrants(args) => Box::pin(args.invoke(executor)).await,
            AzureEntraSpCommand::ApiPermissionCatalogue(args) => {
                Box::pin(args.invoke(executor)).await
            }
        }
    }
}
