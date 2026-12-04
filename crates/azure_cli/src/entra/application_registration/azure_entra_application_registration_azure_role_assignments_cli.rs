use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationAzureRoleAssignmentListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use tracing::warn;

/// List direct and group-based Azure RBAC assignments for an Entra application registration.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Application registration directory object ID.
    #[facet(figue::named, proxy = String)]
    pub application_object_id: EntraApplicationObjectId,

    /// Fetch fresh role assignments, group memberships, and application identity.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        let report = EntraApplicationRegistrationAzureRoleAssignmentListRequest {
            authentication,
            application_object_id: self.application_object_id,
            refresh: self.no_cache,
        }
        .execute(executor)
        .await?;
        if let Some(failure) = &report.roles.membership_failure {
            warn!(error = %failure.report, "Group memberships could not be loaded. Showing direct assignments.");
        }
        Ok(CliOutput::facet(report))
    }
}
