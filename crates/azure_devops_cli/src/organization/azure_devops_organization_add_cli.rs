use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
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

/// Track an Azure DevOps organization on this device.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationAddArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::positional)]
    pub organization: AzureDevOpsOrganizationUrl,

    /// Associated Azure tenant ID. Omit to clear an existing association.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantId>,
}

impl Operation for AzureDevOpsOrganizationAddArgs {
    type Subspace = SingleActionSubspace;
    type Output = TrackedAzureDevOpsOrganization;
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
        Box::pin(async move { self.add(executor.cancellation()).await })
    }
}

impl AzureDevOpsOrganizationAddArgs {
    async fn add(self, cancellation: &CancellationScope) -> Result<TrackedAzureDevOpsOrganization> {
        TrackedAzureDevOpsOrganizationStore::configured()
            .add(
                TrackedAzureDevOpsOrganization {
                    url: self.organization,
                    tenant_id: self.tenant,
                },
                cancellation,
            )
            .await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.add(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationAddArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsOrganizationAddArgs,
    cli {
        ask_by_default: true,
    },
);
