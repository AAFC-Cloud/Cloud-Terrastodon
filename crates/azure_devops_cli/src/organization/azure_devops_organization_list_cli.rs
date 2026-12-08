use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;

/// List Azure DevOps organizations tracked on this device.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationListArgs {}

impl Operation for AzureDevOpsOrganizationListArgs {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<TrackedAzureDevOpsOrganization>;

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
            TrackedAzureDevOpsOrganizationStore::configured()
                .list_visible(executor.account_scope())
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationListArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsOrganizationListArgs,
    cli {
        ask_by_default: true,
    },
);
