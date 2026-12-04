use crate::AzureShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::list_tracked_tenants;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Arguments for listing tracked Azure tenants.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantListArgs {}

impl AzureTenantListArgs {
    pub async fn invoke(&self, _cancellation: &CancellationScope) -> Result<CliOutput> {
        let tenants = list_tracked_tenants().await?;

        Ok(CliOutput::facet(tenants))
    }
}

impl AzureShellCommand for AzureTenantListArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        <Vec<AzureTenantId>>::SHAPE
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureTenantListArgs::invoke(self, executor.cancellation()))
    }
}

cloud_terrastodon_registry::register_agent_command!(AzureTenantListArgs, ask_by_default: true);
