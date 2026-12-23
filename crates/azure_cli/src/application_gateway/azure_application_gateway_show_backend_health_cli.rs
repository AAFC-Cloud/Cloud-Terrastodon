use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureApplicationGatewayListRequest;
use cloud_terrastodon_azure::AzureApplicationGatewayResourceBackendHealthRequest;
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
use tracing::info;

/// Arguments for showing backend health for a single Azure application gateway.
#[derive(Facet, Debug, Clone)]
pub struct AzureApplicationGatewayShowBackendHealthArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Application gateway resource id or resource name.
    #[facet(figue::positional)]
    pub application_gateway: String,
}

impl Operation for AzureApplicationGatewayShowBackendHealthArgs {
    type Subspace = SingleActionSubspace;
    type Output =
        <AzureApplicationGatewayResourceBackendHealthRequest as ExecutableRequest>::Output;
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
            [
                action_subspace_ref::<AzureApplicationGatewayListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureApplicationGatewayResourceBackendHealthRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            let tenant_id = authentication.tenant_id;
            info!(needle = %self.application_gateway, %tenant_id, "Resolving Azure application gateway for backend health");
            let application_gateways = AzureApplicationGatewayListRequest { authentication }
                .execute(&executor)
                .await?;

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
                1 => {
                    let application_gateway = matches.remove(0);
                    let backend_health = AzureApplicationGatewayResourceBackendHealthRequest {
                        authentication,
                        application_gateway_id: (application_gateway.id.clone()),
                    }
                    .execute(&executor)
                    .await?;
                    Ok(backend_health)
                }
                _ => {
                    matches
                        .sort_by_key(|application_gateway| application_gateway.id.expanded_form());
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

impl AzureApplicationGatewayShowBackendHealthArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_application_gateway_show_backend_health(
    args: &mut AzureApplicationGatewayShowBackendHealthArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureApplicationGatewayShowBackendHealthArgs);
cloud_terrastodon_registry::register_operation!(AzureApplicationGatewayShowBackendHealthArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureApplicationGatewayShowBackendHealthArgs,
    prepare_azure_application_gateway_show_backend_health
);
