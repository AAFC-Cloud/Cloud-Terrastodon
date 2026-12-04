use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraServicePrincipalApiPermissionCatalogueGetRequest;
use cloud_terrastodon_azure::EntraServicePrincipalLookupId;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;

/// Show the roles and delegated permission scopes exposed by an Entra service principal.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraServicePrincipalApiPermissionCatalogueArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Resource service principal object ID.
    #[facet(figue::named, proxy = String)]
    pub service_principal_id: EntraServicePrincipalObjectId,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraServicePrincipalApiPermissionCatalogueArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let catalogue = EntraServicePrincipalApiPermissionCatalogueGetRequest {
            authentication: self.authentication.resolve(executor).await?,
            lookup: EntraServicePrincipalLookupId::ObjectId(self.service_principal_id),
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(catalogue))
    }
}
