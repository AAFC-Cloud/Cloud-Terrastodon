use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectWorkItemListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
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
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::num::NonZeroU16;
use std::sync::Arc;

/// List the most recently changed work items in a project.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemRecentArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Maximum number of work items to return.
    #[facet(figue::named, default = AzureDevOpsProjectWorkItemListRequest::DEFAULT_LIMIT)]
    pub limit: NonZeroU16,
    /// Refresh cached results before listing work items.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsWorkItemRecentArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<Vec<Arc<AzureDevOpsWorkItem>>>;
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
            [
                action_subspace_ref::<AzureDevOpsProjectsListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsProjectWorkItemListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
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
            let project_id = match &self.project {
                AzureDevOpsProjectArgument::Id(id) => **id,
                AzureDevOpsProjectArgument::Name(_) => {
                    let projects = AzureDevOpsProjectsListRequest {
                        org_url: Cow::Borrowed(&self.organization),
                        auth_selection,
                    }
                    .execute(&executor)
                    .with_invalidation(self.no_cache)
                    .await?;
                    let Some(project) = projects
                        .iter()
                        .find(|project| self.project.matches(project))
                    else {
                        bail!("No project found matching '{}'.", self.project);
                    };
                    project.id
                }
            };
            AzureDevOpsProjectWorkItemListRequest {
                org_url: Cow::Owned(self.organization),
                project_id,
                auth_selection,
                limit: self.limit,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsWorkItemRecentArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_recent(
    args: &mut AzureDevOpsWorkItemRecentArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemRecentArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemRecentArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemRecentArgs,
    prepare_work_item_recent
);
