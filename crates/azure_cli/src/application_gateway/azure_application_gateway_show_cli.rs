use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureApplicationGatewayListRequest;
use cloud_terrastodon_azure::AzureApplicationGatewayResource;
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

/// Arguments for showing a single Azure application gateway.
#[derive(Facet, Debug, Clone)]
pub struct AzureApplicationGatewayShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Application gateway resource id or resource name.
    #[facet(figue::positional)]
    pub application_gateway: String,
}

impl Operation for AzureApplicationGatewayShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureApplicationGatewayResource>;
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
                AzureApplicationGatewayListRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.application_gateway, tenant_id = %authentication.tenant_id, "Fetching Azure application gateways");
            let application_gateways = AzureApplicationGatewayListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = application_gateways.len(),
                "Fetched Azure application gateways"
            );

            let needle = self.application_gateway.trim();
            let mut matches = application_gateways
                .into_iter()
                .filter(|application_gateway| {
                    application_gateway.id.expanded_form() == needle
                        || application_gateway.name.eq_ignore_ascii_case(needle)
                })
                .collect::<Vec<_>>();

            match matches.len() {
                0 => {
                    bail!("No application gateway found matching '{}'.", needle);
                }
                1 => Ok(matches.remove(0)),
                _ => {
                    matches.sort_by_key(|application_gateway| application_gateway.id.expanded_form());
                    let ids = matches
                        .iter()
                        .map(|application_gateway| application_gateway.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple application gateways matched '{}'. Use a full resource id.\n  {}",
                        needle,
                        ids
                    );
                }
            }
        })
    }
}

impl AzureApplicationGatewayShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_application_gateway_show(
    args: &mut AzureApplicationGatewayShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureApplicationGatewayShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureApplicationGatewayShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureApplicationGatewayShowArgs,
    prepare_azure_application_gateway_show
);
