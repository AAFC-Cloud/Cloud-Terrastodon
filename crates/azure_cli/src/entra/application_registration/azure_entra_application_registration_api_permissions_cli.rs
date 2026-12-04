use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationApiPermissionsRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;

/// List the configured API permissions declared by an Entra application registration.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationApiPermissionsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Entra application registration object ID.
    #[facet(figue::named, proxy = String)]
    pub application_object_id: EntraApplicationObjectId,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraApplicationRegistrationApiPermissionsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        let permissions = EntraApplicationRegistrationApiPermissionsRequest {
            authentication,
            application_object_id: self.application_object_id,
            refresh: self.no_cache,
        }
        .execute(executor)
        .await?;
        Ok(CliOutput::facet(permissions))
    }
}
