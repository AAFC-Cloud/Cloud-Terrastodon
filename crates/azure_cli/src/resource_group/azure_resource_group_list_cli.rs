use crate::prepare_azure_invocation_constraints::prepare_azure_invocation_constraints;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureResourceGroupListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::InvocationConstraints;
use facet::Facet;
use facet::Shape;
use tracing::info;

/// Arguments for listing Azure resource groups.
// TODO: Move to azure_resource_group_list_command.rs as AzureResourceGroupListCommand
// during the workspace CLI leaf naming migration.
#[derive(Facet, Debug, Clone)]
pub struct AzureResourceGroupListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl CliCommand for AzureResourceGroupListArgs {
    fn output_shape(&self) -> &'static Shape {
        <AzureResourceGroupListRequest as ExecutableRequest>::Output::SHAPE
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(InvocationPlan::for_operation::<Self>(
            &[],
            vec![AzureResourceGroupListRequest::plan()],
        ))
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<InvocationConstraints>> {
        Box::pin(prepare_azure_invocation_constraints(
            &mut self.authentication,
            executor,
        ))
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let authentication = self.authentication.resolve(executor).await?;
            info!(tenant_id = %authentication.tenant_id, "Fetching all Azure resource groups");
            let groups = AzureResourceGroupListRequest { authentication }
                .execute(executor)
                .await?;
            info!(count = groups.len(), "Fetched resource groups");
            Ok(CliOutput::facet(groups))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureResourceGroupListArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureResourceGroupListArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[AzureResourceGroupListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        output_shape: None,
        read_only_usage: None,
    },
);
