use arbitrary::Arbitrary;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureResourceGroupListRequest;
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

/// Show a resource group by its fully qualified ARM ID in the selected tenant.
#[derive(Facet, Debug, Clone, Arbitrary)]
pub struct AzureResourceGroupShowArgs {
    #[facet(figue::named, proxy = String)]
    pub resource_group: AzureResourceGroupId,
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Refresh the selected tenant's resource group inventory.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureResourceGroupShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureResourceGroup>;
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
            [action_subspace_ref::<AzureResourceGroupListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            // The list's page stream would publish unrelated groups to the caller.
            AzureResourceGroupListRequest { authentication }
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .await?
                .into_iter()
                .find(|group| {
                    group.id == self.resource_group && group.tenant_id == authentication.tenant_id
                })
                .ok_or_else(|| {
                    eyre::eyre!(
                        "Resource group {} is unavailable in the selected tenant",
                        self.resource_group
                    )
                })
        })
    }
}

async fn prepare_resource_group_show(
    args: &mut AzureResourceGroupShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureResourceGroupShowArgs);
cloud_terrastodon_registry::register_arbitrary!(AzureResourceGroupShowArgs);
cloud_terrastodon_registry::register_operation!(AzureResourceGroupShowArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureResourceGroupShowArgs,
    prepare_resource_group_show
);
