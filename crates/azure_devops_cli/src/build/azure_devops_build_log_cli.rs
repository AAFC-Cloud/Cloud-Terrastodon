use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLogGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLogId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

/// Read an individual log from a pipeline run.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildLogArgs {
    /// Build run ID from `build list`.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildId,
    /// Log ID from `build timeline`.
    #[facet(figue::named)]
    pub log_id: AzureDevOpsBuildLogId,
    /// Organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh the cached log.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsBuildLogArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let log = AzureDevOpsBuildLogGetRequest {
            org_url: Cow::Borrowed(&self.org),
            project: self.project,
            auth_selection,
            build_id: self.id,
            log_id: self.log_id,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet_with_text(
            log,
            |log, writer, cancellation| {
                // Keep the original text in structured output. Terminal output must not
                // execute control sequences embedded in a remote build log.
                for line in log.text.split_inclusive('\n') {
                    cancellation.bail_if_cancelled()?;
                    let mut plain = strip_ansi_escapes::strip_str(line);
                    plain.retain(|c| !c.is_control() || c == '\t' || c == '\n');
                    writer.write_all(plain.as_bytes())?;
                }
                Ok(())
            },
        ))
    }
}
