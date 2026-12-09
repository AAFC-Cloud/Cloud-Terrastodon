use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureResourceListRequest;
use cloud_terrastodon_azure::Resource;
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

/// Arguments for showing a single Azure resource by id or by name.
#[derive(Facet, Debug, Clone)]
pub struct AzureResourceShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Resource id (scope) or resource name.
    #[facet(figue::positional)]
    pub resource: String,
}

impl Operation for AzureResourceShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<Resource>;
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
            [action_subspace_ref::<AzureResourceListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.resource, "Fetching all Azure resources");
            let resources = AzureResourceListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(count = resources.len(), "Fetched Azure resources");

            if let Some(resource) = resources
                .iter()
                .find(|resource| resource.id.expanded_form() == self.resource)
            {
                return Ok(Arc::clone(resource));
            }

            let mut named_matches = resources
                .into_iter()
                .filter(|resource| {
                    resource.name == self.resource
                        || resource.display_name().is_some_and(|x| x == self.resource)
                })
                .collect::<Vec<_>>();

            match named_matches.len() {
                0 => {
                    bail!("No resource found matching '{}'.", self.resource);
                }
                1 => Ok(named_matches.remove(0)),
                _ => {
                    named_matches.sort_by_key(|a| a.id.expanded_form());
                    let ids = named_matches
                        .iter()
                        .map(|resource| resource.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple resources matched '{}'. Use a full resource id.\n  {}",
                        self.resource,
                        ids
                    );
                }
            }
        })
    }
}

impl AzureResourceShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_resource_show(
    args: &mut AzureResourceShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureResourceShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureResourceShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureResourceShowArgs,
    prepare_resource_show
);
