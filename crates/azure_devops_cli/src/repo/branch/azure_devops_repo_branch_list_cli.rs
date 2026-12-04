use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsRepoId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

/// List the Git branches of an Azure Repos repository.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsRepoBranchListArgs {
    /// Organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Repository UUID, which identifies the repository within the organization.
    #[facet(figue::named, proxy = String)]
    pub repo_id: AzureDevOpsRepoId,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh the cached branches.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsRepoBranchListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let branches = AzureDevOpsGitBranchListRequest {
            org_url: Cow::Borrowed(&self.org),
            repo_id: self.repo_id,
            auth_selection,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(branches))
    }
}
