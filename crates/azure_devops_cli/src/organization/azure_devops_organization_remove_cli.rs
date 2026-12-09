use cloud_terrastodon_app::CliOutput;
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
use eyre::bail;
use facet::Facet;
use facet::Shape;

/// Remove a local Azure DevOps organization registration.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationRemoveArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::positional)]
    pub organization: AzureDevOpsOrganizationUrl,
}

impl Operation for AzureDevOpsOrganizationRemoveArgs {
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
        Box::pin(async move { self.remove(executor.cancellation()).await })
    }
}

impl AzureDevOpsOrganizationRemoveArgs {
    async fn remove(
        self,
        cancellation: &CancellationScope,
    ) -> Result<TrackedAzureDevOpsOrganization> {
        let Some(organization) = TrackedAzureDevOpsOrganizationStore::configured()
            .remove(&self.organization, cancellation)
            .await?
        else {
            bail!(
                "Azure DevOps organization '{}' is not tracked on this device",
                self.organization
            );
        };
        Ok(organization)
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.remove(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationRemoveArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsOrganizationRemoveArgs,
    cli {
        ask_by_default: true,
    },
);
