use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantAlias;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::remove_tracked_tenant_aliases;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Arguments for removing aliases from a tracked Azure tenant.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantAliasRemoveArgs {
    /// Tracked tenant id or Cloud Terrastodon alias.
    #[facet(figue::named)]
    pub tenant: AzureTenantArgument<'static>,

    /// One or more aliases to remove from the tracked tenant.
    #[facet(figue::positional)]
    pub aliases: Vec<AzureTenantAlias>,
}

impl Operation for AzureTenantAliasRemoveArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureTenantAlias>;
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
        Box::pin(async move { self.remove(executor.cancellation()).await })
    }
}

impl AzureTenantAliasRemoveArgs {
    async fn remove(self, cancellation: &CancellationScope) -> Result<Vec<AzureTenantAlias>> {
        let tenant_id = self.tenant.resolve(cancellation).await?;
        remove_tracked_tenant_aliases(tenant_id, &self.aliases).await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.remove(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantAliasRemoveArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantAliasRemoveArgs,
    cli {
        ask_by_default: true,
    },
);
