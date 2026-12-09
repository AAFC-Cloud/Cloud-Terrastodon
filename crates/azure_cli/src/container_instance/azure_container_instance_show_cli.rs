use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureContainerInstanceListRequest;
use cloud_terrastodon_azure::AzureContainerInstanceResource;
use cloud_terrastodon_azure::Scope;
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
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use tracing::info;

/// Arguments for showing a single Azure Container Instance container group.
#[derive(Facet, Debug, Clone)]
pub struct AzureContainerInstanceShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Container Instance resource id, resource name, IP address, or FQDN.
    #[facet(figue::positional)]
    pub container_instance: String,
}

impl Operation for AzureContainerInstanceShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureContainerInstanceResource>;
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
            info!(
                needle = %self.container_instance,
                tenant_id = %authentication.tenant_id,
                "Fetching Azure container instances"
            );
            let container_instances = AzureContainerInstanceListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = container_instances.len(),
                "Fetched Azure container instances"
            );

            let needle = self.container_instance.trim();
            let mut matches = container_instances
                .into_iter()
                .filter(|container_instance| {
                    container_instance.id.expanded_form() == needle
                        || container_instance.name.eq_ignore_ascii_case(needle)
                        || container_instance
                            .properties
                            .ip_address
                            .as_ref()
                            .and_then(|address| address.ip)
                            .map(|ip| ip.to_string() == needle)
                            .unwrap_or(false)
                        || container_instance
                            .properties
                            .ip_address
                            .as_ref()
                            .and_then(|address| address.fqdn.as_deref())
                            .map(|fqdn| fqdn.eq_ignore_ascii_case(needle))
                            .unwrap_or(false)
                })
                .collect::<Vec<_>>();

            match matches.len() {
                0 => {
                    bail!("No container instance found matching '{}'.", needle);
                }
                1 => Ok(matches.remove(0)),
                _ => {
                    matches.sort_by_key(|container_instance| container_instance.id.expanded_form());
                    let ids = matches
                        .iter()
                        .map(|container_instance| container_instance.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple container instances matched '{}'. Use a full resource id.\n  {}",
                        needle,
                        ids
                    );
                }
            }
        })
    }
}

impl AzureContainerInstanceShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_container_instance_show(
    args: &mut AzureContainerInstanceShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureContainerInstanceShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureContainerInstanceShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureContainerInstanceShowArgs,
    prepare_azure_container_instance_show
);
