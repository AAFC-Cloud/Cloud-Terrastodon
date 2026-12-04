use crate::AzureShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureResourceGroupListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use tracing::info;

/// Arguments for listing Azure resource groups.
#[derive(Facet, Debug, Clone)]
pub struct AzureResourceGroupListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl AzureResourceGroupListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        info!(tenant_id = %authentication.tenant_id, "Fetching all Azure resource groups");
        let groups = AzureResourceGroupListRequest { authentication }
            .execute(executor)
            .await?;
        info!(count = groups.len(), "Fetched resource groups");

        Ok(CliOutput::facet(groups))
    }
}

impl AzureShellCommand for AzureResourceGroupListArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        <AzureResourceGroupListRequest as ExecutableRequest>::Output::SHAPE
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<AzureBearerAuthenticationSelection>> {
        Box::pin(async move {
            let authentication = self
                .authentication
                .resolve(executor)
                .await
                .wrap_err("resolving the standalone shell's Azure identity")?;
            // Execution uses the same canonical identity shown for approval.
            self.authentication = authentication.into();
            Ok(Some(authentication))
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureResourceGroupListArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_agent_command!(AzureResourceGroupListArgs, ask_by_default: true);
