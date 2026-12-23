use crate::AzureTenantArgumentExt;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::AzureTenantArgument;
use cloud_terrastodon_azure_types::AzureTenantId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;

/// Resolve an explicit tenant ID, tracked alias, or configured Cloud Terrastodon default.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct AzureTenantIdResolveRequest {
    pub tenant: Option<AzureTenantArgument<'static>>,
}

impl Operation for AzureTenantIdResolveRequest {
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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move { self.tenant.resolve(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantIdResolveRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureTenantIdResolveRequest);
cloud_terrastodon_registry::register_operation!(AzureTenantIdResolveRequest);
