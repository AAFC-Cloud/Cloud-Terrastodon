use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use facet::Facet;
use std::borrow::Cow;

/// Show the timeline records for a pipeline run, including stages, jobs, and tasks.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildTimelineArgs {
    /// Build run ID from `build list`.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildId,
    /// Organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Nested timeline ID. Defaults to the run's main timeline.
    #[facet(figue::named)]
    pub timeline_id: Option<AzureDevOpsBuildTimelineId>,
    /// Refresh the cached timeline.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureDevOpsBuildTimelineArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let timeline = AzureDevOpsBuildTimelineGetRequest {
            org_url: Cow::Borrowed(&self.org),
            project: self.project,
            auth_selection,
            build_id: self.id,
            timeline_id: self.timeline_id,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        Ok(CliOutput::facet_with_pipeline_rows(timeline, |timeline| {
            &timeline.records
        }))
    }
}
