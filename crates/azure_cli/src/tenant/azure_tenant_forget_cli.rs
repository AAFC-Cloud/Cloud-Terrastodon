use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::forget_tracked_tenant;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;

/// Arguments for forgetting a tracked Azure tenant.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantForgetArgs {
    /// Tenant id (GUID) or alias to forget.
    #[facet(figue::positional)]
    pub tenant: AzureTenantArgument<'static>,
}

impl Operation for AzureTenantForgetArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureTenantId;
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.forget(executor.cancellation()).await })
    }
}

impl AzureTenantForgetArgs {
    async fn forget(self, cancellation: &CancellationScope) -> Result<AzureTenantId> {
        let tenant_id = self.tenant.resolve(cancellation).await?;
        let Some(tenant_id) = forget_tracked_tenant(tenant_id).await? else {
            bail!("Tracked tenant '{}' was not found.", tenant_id);
        };

        Ok(tenant_id)
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.forget(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantForgetArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantForgetArgs,
    cli {
        ask_by_default: true,
    },
);
