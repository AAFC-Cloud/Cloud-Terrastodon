use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzurePublicIpListRequest;
use cloud_terrastodon_azure::AzurePublicIpResource;
use cloud_terrastodon_azure::Scope;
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
use tracing::info;

/// Arguments for showing a single Azure public IP address.
#[derive(Facet, Debug, Clone)]
pub struct AzurePublicIpShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Public IP resource id, resource name, IP address, or FQDN.
    #[facet(figue::positional)]
    pub public_ip: String,
}

impl Operation for AzurePublicIpShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzurePublicIpResource>;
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
            [action_subspace_ref::<AzurePublicIpListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.public_ip, tenant_id = %authentication.tenant_id, "Fetching Azure public IP addresses");
            let public_ips = AzurePublicIpListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = public_ips.len(),
                "Fetched Azure public IP addresses"
            );

            let needle = self.public_ip.trim();
            let mut matches = public_ips
                .into_iter()
                .filter(|public_ip| {
                    public_ip.id.expanded_form() == needle
                        || public_ip.name.eq_ignore_ascii_case(needle)
                        || public_ip
                            .properties
                            .ip_address
                            .map(|ip| ip.to_string() == needle)
                            .unwrap_or(false)
                        || public_ip
                            .properties
                            .dns_settings
                            .as_ref()
                            .and_then(|dns| dns.fqdn.as_deref())
                            .map(|fqdn| fqdn.eq_ignore_ascii_case(needle))
                            .unwrap_or(false)
                })
                .collect::<Vec<_>>();

            match matches.len() {
                0 => {
                    bail!("No public IP found matching '{}'.", needle);
                }
                1 => Ok(matches.remove(0)),
                _ => {
                    matches.sort_by_key(|public_ip| public_ip.id.expanded_form());
                    let ids = matches
                        .iter()
                        .map(|public_ip| public_ip.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple public IPs matched '{}'. Use a full resource id.\n  {}",
                        needle,
                        ids
                    );
                }
            }
        })
    }
}

impl AzurePublicIpShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_public_ip_show(
    args: &mut AzurePublicIpShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzurePublicIpShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzurePublicIpShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzurePublicIpShowArgs,
    prepare_public_ip_show
);
