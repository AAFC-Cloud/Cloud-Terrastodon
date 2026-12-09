use super::CognitiveServicesAccountArgument;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureCognitiveServicesAccountListRequest;
use cloud_terrastodon_azure::AzureCognitiveServicesAccountResource;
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

/// Arguments for showing a single Azure Cognitive Services account.
#[derive(Facet, Debug, Clone)]
pub struct AzureCognitiveServicesShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Cognitive Services account resource id, resource name, or wildcard pattern.
    #[facet(figue::positional)]
    pub cognitive_services_account: CognitiveServicesAccountArgument<'static>,
}

impl Operation for AzureCognitiveServicesShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureCognitiveServicesAccountResource>;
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
                AzureCognitiveServicesAccountListRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let Self {
                authentication,
                cognitive_services_account,
            } = self;
            let authentication = authentication.resolve(&executor).await?;
            let accounts = AzureCognitiveServicesAccountListRequest { authentication }
                .execute(&executor)
                .await?;
            let mut matches = accounts
                .into_iter()
                .filter(|item| cognitive_services_account.matches(item))
                .collect::<Vec<_>>();

            match matches.len() {
                0 => {
                    bail!(
                        "No Cognitive Services account found matching '{}'.",
                        cognitive_services_account
                    );
                }
                1 => Ok(matches.remove(0)),
                _ => {
                    matches.sort_by_key(|account| account.id.expanded_form());
                    let ids = matches
                        .iter()
                        .map(|account| account.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple Cognitive Services accounts matched '{}'. Use a full resource id.\n  {}",
                        cognitive_services_account,
                        ids
                    );
                }
            }
        })
    }
}

impl AzureCognitiveServicesShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_cognitive_services_show(
    args: &mut AzureCognitiveServicesShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureCognitiveServicesShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureCognitiveServicesShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureCognitiveServicesShowArgs,
    prepare_azure_cognitive_services_show
);
