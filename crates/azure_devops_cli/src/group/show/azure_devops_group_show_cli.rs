use crate::group::group_members::find_matching_group;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGroup;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListSubspace;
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
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::sync::Arc;

/// Show details for a single project-scoped Azure DevOps Graph group.
///
/// Backed by [Graph Groups List (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/groups/list?view=azure-devops-rest-7.1)
/// scoped to the selected project.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsGroupShowArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,

    /// Group descriptor (`vssgp.*` or `aadgp.*`), display name, principal name, or origin id.
    #[facet(figue::positional, proxy = String)]
    pub group: AzureDevOpsGroupArgument,
}

impl Operation for AzureDevOpsGroupShowArgs {
    type Subspace = AzureDevOpsGroupsListSubspace;
    type Output = Arc<AzureDevOpsGroup>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        match &self.project {
            AzureDevOpsProjectArgument::Id(_) => AzureDevOpsGroupsListSubspace::ById,
            AzureDevOpsProjectArgument::Name(_) => AzureDevOpsGroupsListSubspace::ByName,
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<AzureDevOpsGroupsListRequest<'static>>(
                subspace,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self.authentication.resolve(&self.organization, &executor).await?;
            let groups = AzureDevOpsGroupsListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            find_matching_group(
                groups,
                &self.group,
                "Specify the group principal name or descriptor.",
            )
        })
    }
}

async fn prepare_group_show(
    args: &mut AzureDevOpsGroupShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupShowArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsGroupShowArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsGroupShowArgs, prepare_group_show);
