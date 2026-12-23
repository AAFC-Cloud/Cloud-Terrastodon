use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureResourceListRequest;
use cloud_terrastodon_azure::Resource;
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
use nucleo::Nucleo;
use nucleo::pattern::CaseMatching;
use nucleo::pattern::Normalization;
use std::collections::HashSet;
use std::sync::Arc;
use tracing::info;

/// Find Azure resources where the serialized JSON contains the provided text.
#[derive(Facet, Debug, Clone)]
pub struct AzureFindArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Text to search for in each resource JSON payload.
    #[facet(figue::positional)]
    pub text: String,
}

impl Operation for AzureFindArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<Resource>>;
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
            [action_subspace_ref::<AzureResourceListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.text, "Fetching all Azure resources");
            let resources = AzureResourceListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(count = resources.len(), "Fetched Azure resources");

            let serialized_resources = resources
                .iter()
                .map(facet_json::to_string)
                .collect::<Result<Vec<_>, _>>()
                .wrap_err("Serializing Azure resources for text search")?;

            let mut nucleo: Nucleo<usize> =
                Nucleo::new(nucleo::Config::DEFAULT, Arc::new(|| {}), None, 1);
            for idx in 0..resources.len() {
                nucleo.injector().push(idx, |x, cols| {
                    cols[0] = serialized_resources[*x].as_str().into();
                });
            }

            nucleo.pattern.reparse(
                0,
                &self.text,
                CaseMatching::Ignore,
                Normalization::Smart,
                false,
            );
            let _ = nucleo.tick(10_000);

            let snapshot = nucleo.snapshot();
            let matched_indices: HashSet<usize> =
                snapshot.matched_items(..).map(|item| *item.data).collect();
            let matches: Vec<Arc<Resource>> = resources
                .into_iter()
                .enumerate()
                .filter_map(|(idx, resource)| matched_indices.contains(&idx).then_some(resource))
                .collect();

            info!(needle = %self.text, matches = matches.len(), "Completed resource JSON search");

            Ok(matches)
        })
    }
}

impl AzureFindArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_find(
    args: &mut AzureFindArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureFindArgs);
cloud_terrastodon_registry::register_operation!(AzureFindArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(AzureFindArgs, prepare_azure_find);
