use crate::group::group_members::find_matching_group;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGroup;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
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
use std::sync::Arc;

/// Show details for a single organization-scoped Azure DevOps Graph group.
///
/// Backed by [Graph Groups List (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/groups/list?view=azure-devops-rest-7.1)
/// at organization scope.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationGroupShowArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,

    /// Group descriptor (`vssgp.*` or `aadgp.*`), display name, principal name, or origin id.
    #[facet(figue::positional, proxy = String)]
    pub group: AzureDevOpsGroupArgument,
}

impl Operation for AzureDevOpsOrganizationGroupShowArgs {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<AzureDevOpsGroup>;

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
                AzureDevOpsOrganizationGroupsListRequest,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let groups = AzureDevOpsOrganizationGroupsListRequest {
                organization: self.organization,
                authentication,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            find_matching_group(
                groups,
                &self.group,
                "Specify the full principal name or descriptor, or use `project group` with --project.",
            )
        })
    }
}

async fn prepare_organization_group_show(
    args: &mut AzureDevOpsOrganizationGroupShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationGroupShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsOrganizationGroupShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsOrganizationGroupShowArgs,
    prepare_organization_group_show
);
