use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationOwnerListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;

/// List the direct owners of an Entra application registration.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationOwnersArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Entra application registration object ID.
    #[facet(figue::named, proxy = String)]
    pub application_object_id: EntraApplicationObjectId,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraApplicationRegistrationOwnersArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        let owners = EntraApplicationRegistrationOwnerListRequest {
            authentication,
            application_object_id: self.application_object_id,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;

        Ok(CliOutput::facet(owners))
    }
}
