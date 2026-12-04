use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemAncestorListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemAncestorsArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Starting parent ID. Repeat for multiple parent chains.
    #[facet(figue::named)]
    pub parent: Vec<AzureDevOpsWorkItemId>,
    /// Refresh cached data before reading.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsWorkItemAncestorsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        eyre::ensure!(!self.parent.is_empty(), "Specify at least one parent ID");
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let values = AzureDevOpsWorkItemAncestorListRequest {
            org_url: Cow::Owned(self.org),
            project: self.project,
            auth_selection,
            parent_ids: self.parent,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(values))
    }
}
