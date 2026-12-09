use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureContainerInstanceListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use tracing::info;

/// Arguments for listing Azure Container Instance container groups.
#[derive(Facet, Debug, Clone)]
pub struct AzureContainerInstanceListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl Operation for AzureContainerInstanceListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <AzureContainerInstanceListRequest as ExecutableRequest>::Output;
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
        ActionSubspaceSpec::new(
            &[],
            [legacy_request_subspace_ref::<
                AzureContainerInstanceListRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(tenant_id = %authentication.tenant_id, "Fetching Azure container instances");
            let container_instances = AzureContainerInstanceListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = container_instances.len(),
                "Fetched Azure container instances"
            );

            Ok(container_instances)
        })
    }
}

impl AzureContainerInstanceListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_container_instance_list(
    args: &mut AzureContainerInstanceListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureContainerInstanceListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureContainerInstanceListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureContainerInstanceListArgs,
    prepare_azure_container_instance_list
);
