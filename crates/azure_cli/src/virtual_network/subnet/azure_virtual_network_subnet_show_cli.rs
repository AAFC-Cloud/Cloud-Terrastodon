use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureSubnetArgument;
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
use eyre::bail;
use facet::Facet;
use facet::Shape;

/// Show one subnet's modeled prefixes, policies, delegations, and resource references.
#[derive(Debug, Clone, Facet)]
pub struct AzureVirtualNetworkSubnetShowArgs {
    /// Subnet name or full Azure resource ID, matched without case sensitivity.
    /// Must match exactly one subnet within the selected virtual networks.
    #[facet(figue::positional, figue::label = "SUBNET")]
    pub subnet: AzureSubnetArgument,
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Restrict the search to matching virtual networks by name or full resource ID.
    #[facet(figue::named)]
    pub vnet: Option<AzureVirtualNetworkArgument>,
    /// Refresh the tenant's virtual-network inventory before matching subnets.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl Operation for AzureVirtualNetworkSubnetShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Subnet;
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
                .filter(|subnet| self.subnet.matches_id(&subnet.id))
                .collect::<Vec<_>>();
            match subnets.len() {
                0 => {
                    bail!(
                        "No subnet found matching '{}' in the selected virtual networks.",
                        self.subnet
                    );
                }
                1 => Ok(subnets.remove(0).clone()),
                count => {
                    subnets.sort_by_key(|subnet| subnet.id.expanded_form());
                    let ids = subnets
                        .iter()
                        .map(|subnet| subnet.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "{count} subnets matched '{}'. Use --vnet or a full subnet resource ID.\n  {ids}",
                        self.subnet
                    );
                }
            }
        })
    }
}

impl AzureVirtualNetworkSubnetShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_virtual_network_subnet_show(
    args: &mut AzureVirtualNetworkSubnetShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureVirtualNetworkSubnetShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureVirtualNetworkSubnetShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureVirtualNetworkSubnetShowArgs,
    prepare_virtual_network_subnet_show
);
