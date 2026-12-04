use super::AzureDevOpsPipelineVariable;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure::EntraDirectoryObjectsByIdsRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;
use tracing::warn;

/// List a pipeline's variables and resolve public values that match Entra object IDs.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionVariablesArgs {
    /// Build definition ID.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildDefinitionId,
    /// Organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh the definition and matching directory objects.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsBuildDefinitionVariablesArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let definition = AzureDevOpsBuildDefinitionGetRequest {
            org_url: Cow::Borrowed(&self.org),
            project: self.project,
            auth_selection,
            definition_id: self.id,
            revision: None,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        let ids = AzureDevOpsPipelineVariable::directory_ids(&definition);
        let objects = if ids.is_empty() {
            None
        } else {
            let lookup = async {
                let authentication = match auth_selection {
                    AzureDevOpsAuthSelection::Bearer(selection) => selection,
                    AzureDevOpsAuthSelection::PersonalAccessToken { .. } => {
                        let org = TrackedAzureDevOpsOrganizationStore::configured()
                            .show(&self.org)
                            .await?;
                        let Some(tenant_id) = org.and_then(|org| org.tenant_id) else {
                            return Ok(None);
                        };
                        executor.resolve_azure_authentication(tenant_id, None, AuthSource::Auto)?
                    }
                };
                let objects = EntraDirectoryObjectsByIdsRequest {
                    ids,
                    authentication,
                }
                .execute(executor)
                .with_invalidation(self.no_cache)
                .await?;
                eyre::Ok(Some(
                    objects
                        .into_iter()
                        .map(|object| (*object.id().as_ref(), object))
                        .collect(),
                ))
            }
            .await;
            executor.cancellation().bail_if_cancelled()?;
            match lookup {
                Ok(objects) => objects,
                Err(error) => {
                    warn!(%error, "Could not resolve Entra IDs in pipeline variables");
                    None
                }
            }
        };
        Ok(CliOutput::facet(AzureDevOpsPipelineVariable::list(
            &definition,
            objects.as_ref(),
        )))
    }
}
