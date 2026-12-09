use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureVirtualNetworkArgument;
use cloud_terrastodon_azure::AzureVirtualNetworkListRequest;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::Subnet;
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
use facet::Facet;
use facet::Shape;

/// List modeled subnets from the tenant's cached virtual-network inventory.
#[derive(Debug, Clone, Facet)]
pub struct AzureVirtualNetworkSubnetListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Virtual-network name or full resource ID. Include subnets from every matching network.
    /// Omit to list subnets across the tenant.
    #[facet(figue::named)]
    pub vnet: Option<AzureVirtualNetworkArgument>,
    /// Refresh the tenant's virtual-network inventory before listing subnets.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl Operation for AzureVirtualNetworkSubnetListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Subnet>;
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
            let mut subnets = networks
                .iter()
                .filter(|network| {
                    self.vnet
                        .as_ref()
                        .is_none_or(|vnet| vnet.matches_id(&network.id))
                })
                .flat_map(|network| network.properties.subnets.iter())
                .collect::<Vec<_>>();
            subnets.sort_by_key(|subnet| subnet.id.expanded_form());
            Ok(subnets.into_iter().cloned().collect())
        })
    }
}

impl AzureVirtualNetworkSubnetListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_virtual_network_subnet_list(
    args: &mut AzureVirtualNetworkSubnetListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureVirtualNetworkSubnetListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureVirtualNetworkSubnetListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureVirtualNetworkSubnetListArgs,
    prepare_virtual_network_subnet_list
);
