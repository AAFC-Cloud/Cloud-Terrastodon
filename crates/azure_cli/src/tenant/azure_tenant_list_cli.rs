use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantListEntry;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Arguments for listing tracked Azure tenants.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantListArgs {}

impl Operation for AzureTenantListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureTenantListEntry>;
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
        Box::pin(async move {
            AzureTenantListEntry::list(executor.cancellation(), executor.account_scope()).await
        })
    }
}

impl AzureTenantListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.clone().execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantListArgs,
    cli {
        ask_by_default: true,
    },
);
