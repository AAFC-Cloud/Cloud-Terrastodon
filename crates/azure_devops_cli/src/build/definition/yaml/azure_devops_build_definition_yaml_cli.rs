use crate::build::output;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionYamlGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

/// Read a pipeline's configured YAML file from Azure Repos Git.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionYamlArgs {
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
    /// Git branch. Defaults to the pipeline's configured branch or the repository default.
    #[facet(figue::named)]
    pub branch: Option<AzureDevOpsGitBranchName>,
    /// Refresh the definition and the file before reading.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsBuildDefinitionYamlArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let file = AzureDevOpsBuildDefinitionYamlGetRequest {
            org_url: Cow::Borrowed(&self.org),
            project: self.project,
            auth_selection,
            definition_id: self.id,
            branch: self.branch,
            refresh: self.no_cache,
        }
        .execute(executor)
        .await?;
        Ok(CliOutput::facet_with_text(
            file,
            |file, writer, cancellation| {
                // Preserve YAML indentation and newlines while preventing terminal control sequences.
                for line in file.content.split_inclusive('\n') {
                    cancellation.bail_if_cancelled()?;
                    let clean = output::terminal_text(
                        line.strip_suffix('\n')
                            .unwrap_or(line)
                            .trim_end_matches('\r'),
                    );
                    writer.write_all(clean.as_bytes())?;
                    if line.ends_with('\n') {
                        writer.write_all(b"\n")?;
                    }
                }
                Ok(())
            },
        ))
    }
}
