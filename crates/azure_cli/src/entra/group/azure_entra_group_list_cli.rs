use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupListByMemberRequest;
use cloud_terrastodon_azure::EntraGroupListRequest;
use cloud_terrastodon_azure::EntraPrincipalId;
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
use std::sync::Arc;
use tracing::info;

/// List Entra (Azure AD) groups.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Only list groups containing this principal, including nested group membership.
    #[facet(figue::named)]
    pub for_member: Option<EntraPrincipalId>,

    /// Refresh the cached group list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraGroupListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.clone().execute(executor).await?))
    }
}

impl Operation for AzureEntraGroupListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <EntraGroupListRequest as ExecutableRequest>::Output;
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
                action_subspace_ref::<EntraGroupListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<EntraGroupListByMemberRequest>(SingleActionSubspace::Default),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            match self.for_member {
                Some(principal_id) => {
                    info!(tenant_id = %authentication.tenant_id, %principal_id, "Fetching Entra groups for principal");
                    Ok(Arc::new(
                        EntraGroupListByMemberRequest {
                            principal_id,
                            authentication,
                        }
                        .execute(&executor)
                        .with_invalidation(self.no_cache)
                        .await?,
                    ))
                }
                None => {
                    info!(tenant_id = %authentication.tenant_id, "Fetching Entra groups");
                    EntraGroupListRequest { authentication }
                        .execute(&executor)
                        .with_invalidation(self.no_cache)
                        .await
                }
            }
        })
    }
}

async fn prepare_entra_group_list(
    args: &mut AzureEntraGroupListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraGroupListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraGroupListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraGroupListArgs,
    prepare_entra_group_list
);
