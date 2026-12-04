use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionSecurityRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

/// Show the pipeline and inherited project entries from the Azure DevOps Build security namespace.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionSecurityArgs {
    /// Build definition ID.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildDefinitionId,
    /// Organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project ID. The Build security namespace uses the project's UUID in its token.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectId,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh cached entries and identity names.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsBuildDefinitionSecurityArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let report = AzureDevOpsBuildDefinitionSecurityRequest {
            org_url: Cow::Borrowed(&self.org),
            project_id: self.project,
            auth_selection,
            definition_id: self.id,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet(report))
    }
}
