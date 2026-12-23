use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimeline;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::sync::Arc;

/// Show the timeline records for a pipeline run, including stages, jobs, and tasks.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildTimelineArgs {
    /// Build run ID from `build list`.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildId,
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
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

impl Operation for AzureDevOpsBuildTimelineArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureDevOpsBuildTimeline>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<
                AzureDevOpsBuildTimelineGetRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            AzureDevOpsBuildTimelineGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
                build_id: self.id,
                timeline_id: self.timeline_id,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsBuildTimelineArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_pipeline_rows(
            self.execute(executor).await?,
            |timeline| &timeline.records,
        ))
    }
}

async fn prepare_build_timeline(
    args: &mut AzureDevOpsBuildTimelineArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildTimelineArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsBuildTimelineArgs, prepare_build_timeline);
