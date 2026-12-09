use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::set_default_tenant_id;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;

/// Configure the Cloud Terrastodon tenant used when a command resolves an omitted tenant.
#[derive(Debug, Clone, Facet)]
pub struct AzureTenantDefaultArgs {
    /// Tracked tenant ID or alias. This never changes the active Azure CLI account.
    #[facet(figue::positional)]
    pub tenant: AzureTenantArgument<'static>,
}

impl Operation for AzureTenantDefaultArgs {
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
        Box::pin(async move { self.set_default(executor.cancellation()).await })
    }
}

impl AzureTenantDefaultArgs {
    async fn set_default(self, cancellation: &CancellationScope) -> eyre::Result<AzureTenantId> {
        let tenant = self.tenant.resolve(cancellation).await?;
        set_default_tenant_id(tenant, cancellation).await?;
        Ok(tenant)
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> eyre::Result<CliOutput> {
        Ok(CliOutput::facet(self.set_default(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantDefaultArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantDefaultArgs,
    cli {
        ask_by_default: true,
    },
);
