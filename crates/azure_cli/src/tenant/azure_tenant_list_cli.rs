use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantListEntry;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_registry::Effect;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Arguments for listing tracked Azure tenants.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantListArgs {}

impl AzureTenantListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let tenants =
            AzureTenantListEntry::list(executor.cancellation(), executor.account_scope()).await?;
        Ok(CliOutput::facet(tenants))
    }
}

impl CliCommand for AzureTenantListArgs {
    fn output_shape(&self) -> &'static Shape {
        <Vec<AzureTenantListEntry>>::SHAPE
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureTenantListArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantListArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureTenantListArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[Effect::Read],
        requests: &[],
        output_shape: None,
        read_only_usage: None,
    },
);
