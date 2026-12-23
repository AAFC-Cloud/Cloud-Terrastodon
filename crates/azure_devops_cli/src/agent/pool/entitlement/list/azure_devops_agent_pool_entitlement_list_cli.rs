use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsAgentPoolArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsAgentPoolEntitlement;
use cloud_terrastodon_azure_devops::AzureDevOpsAgentPoolEntitlementListForProjectRequest;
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

/// List Azure DevOps agent pool entitlements (queues) in a project.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsAgentPoolEntitlementListArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(figue::named)]
    pub pool: Option<AzureDevOpsAgentPoolArgument<'static>>,
}

impl Operation for AzureDevOpsAgentPoolEntitlementListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<AzureDevOpsAgentPoolEntitlement>>;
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
                AzureDevOpsAgentPoolEntitlementListForProjectRequest<'static>,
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
            let entitlements = AzureDevOpsAgentPoolEntitlementListForProjectRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            let entitlements: Vec<_> = entitlements
                .into_iter()
                .filter(|entitlement| {
                    self.pool
                        .as_ref()
                        .is_none_or(|pool| pool.matches_entitlement(entitlement))
                })
                .collect();
            Ok(entitlements)
        })
    }
}

impl AzureDevOpsAgentPoolEntitlementListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_devops_agent_pool_entitlement_list(
    args: &mut AzureDevOpsAgentPoolEntitlementListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsAgentPoolEntitlementListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsAgentPoolEntitlementListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsAgentPoolEntitlementListArgs,
    prepare_azure_devops_agent_pool_entitlement_list
);
