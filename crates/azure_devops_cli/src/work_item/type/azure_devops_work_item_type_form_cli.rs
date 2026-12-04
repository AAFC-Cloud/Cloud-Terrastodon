use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemType;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeFormGetRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

/// Show the process form layout and field constraints for a work item type.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemTypeFormArgs {
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item type name or reference name.
    #[facet(figue::positional)]
    pub name: AzureDevOpsWorkItemType,
    /// Refresh the project's cached form metadata.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsWorkItemTypeFormArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let form = AzureDevOpsWorkItemTypeFormGetRequest {
            org_url: Cow::Owned(self.org),
            project: self.project,
            auth_selection,
            name: self.name,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(form))
    }
}
