use super::AzureTenantAliasListOutput;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::list_tracked_tenant_aliases;
use cloud_terrastodon_azure::list_tracked_tenant_aliases_for;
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

/// Arguments for listing aliases for tracked Azure tenants.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantAliasListArgs {
    /// Optional tracked tenant id or Cloud Terrastodon alias to filter by.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,
}

impl Operation for AzureTenantAliasListArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureTenantAliasListOutput;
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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.load(executor.cancellation()).await })
    }
}

impl AzureTenantAliasListArgs {
    async fn load(self, cancellation: &CancellationScope) -> Result<AzureTenantAliasListOutput> {
        if let Some(tenant) = self.tenant {
            let tenant_id = tenant.resolve(cancellation).await?;
            let mut aliases = list_tracked_tenant_aliases_for(tenant_id).await?;
            aliases.sort();
            Ok(AzureTenantAliasListOutput::ForTenant(aliases))
        } else {
            let aliases = list_tracked_tenant_aliases().await?;
            Ok(AzureTenantAliasListOutput::All(aliases))
        }
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        match self.load(cancellation).await? {
            AzureTenantAliasListOutput::ForTenant(aliases) => Ok(CliOutput::facet(aliases)),
            AzureTenantAliasListOutput::All(aliases) => Ok(CliOutput::facet(aliases)),
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantAliasListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantAliasListArgs,
    cli {
        ask_by_default: true,
    },
);
