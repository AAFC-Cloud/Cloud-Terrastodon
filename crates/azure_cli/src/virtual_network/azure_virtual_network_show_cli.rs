use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureVirtualNetworkArgument;
use cloud_terrastodon_azure::AzureVirtualNetworkListRequest;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::VirtualNetwork;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;

/// Show one virtual network, including its modeled address spaces, subnets, and peerings.
#[derive(Debug, Clone, Facet)]
pub struct AzureVirtualNetworkShowArgs {
    /// Virtual-network name or full Azure resource ID, matched without case sensitivity.
    /// Must match exactly one virtual network.
    #[facet(figue::positional, figue::label = "VNET")]
    pub virtual_network: AzureVirtualNetworkArgument,
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Refresh the tenant's virtual-network inventory before matching networks.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl Operation for AzureVirtualNetworkShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<VirtualNetwork>;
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
            [action_subspace_ref::<AzureVirtualNetworkListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            let networks = AzureVirtualNetworkListRequest { authentication }
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .await?;
            let mut networks = networks
                .into_iter()
                .filter(|network| self.virtual_network.matches_id(&network.id))
                .collect::<Vec<_>>();
            match networks.len() {
                0 => {
                    bail!(
                        "No virtual network found matching '{}'.",
                        self.virtual_network
                    );
                }
                1 => Ok(networks.remove(0)),
                count => {
                    networks.sort_by_cached_key(|network| {
                        let id = network.id.expanded_form();
                        (id.to_ascii_lowercase(), id)
                    });
                    let ids = networks
                        .iter()
                        .map(|network| network.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "{count} virtual networks matched '{}'. Use a full resource ID.\n  {ids}",
                        self.virtual_network
                    );
                }
            }
        })
    }
}

impl AzureVirtualNetworkShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_virtual_network_show(
    args: &mut AzureVirtualNetworkShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureVirtualNetworkShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureVirtualNetworkShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureVirtualNetworkShowArgs,
    prepare_virtual_network_show
);
