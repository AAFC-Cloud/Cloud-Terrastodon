use super::AzureEntraUserShowOutput;
use super::AzureEntraUserShowSubspace;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUserArgument;
use cloud_terrastodon_azure::EntraUserDetailsGetRequest;
use cloud_terrastodon_azure::EntraUserGetRequest;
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
use tracing::info;

/// Show a single Entra (Azure AD) user.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraUserShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// User object id or user principal name.
    #[facet(figue::positional)]
    pub user: EntraUserArgument<'static>,

    /// Include extended directory attributes such as sign-in identities and mail aliases.
    #[facet(figue::named, default)]
    pub deep: bool,

    /// Refresh cached user details.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureEntraUserShowArgs {
    type Subspace = AzureEntraUserShowSubspace;
    type Output = AzureEntraUserShowOutput;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.deep {
            AzureEntraUserShowSubspace::Deep
        } else {
            AzureEntraUserShowSubspace::Summary
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            AzureEntraUserShowSubspace::Summary => ActionSubspaceSpec::new(
                &[],
                [action_subspace_ref::<EntraUserGetRequest<'static>>(
                    SingleActionSubspace::Default,
                )],
            ),
            AzureEntraUserShowSubspace::Deep => ActionSubspaceSpec::new(
                &[],
                [action_subspace_ref::<EntraUserDetailsGetRequest<'static>>(
                    SingleActionSubspace::Default,
                )],
            ),
        }
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.user, tenant_id = %authentication.tenant_id, "Fetching user");

            if self.deep {
                let details = EntraUserDetailsGetRequest {
                    lookup: self.user,
                    authentication,
                }
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .await?;
                return Ok(AzureEntraUserShowOutput::Deep(details));
            }
            let user = EntraUserGetRequest {
                lookup: self.user,
                authentication,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;

            Ok(AzureEntraUserShowOutput::Summary(user))
        })
    }
}

impl AzureEntraUserShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.execute(executor).await? {
            AzureEntraUserShowOutput::Summary(user) => Ok(CliOutput::facet(user)),
            AzureEntraUserShowOutput::Deep(details) => Ok(CliOutput::facet(details)),
        }
    }
}

async fn prepare_azure_entra_user_show(
    args: &mut AzureEntraUserShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraUserShowArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraUserShowArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(AzureEntraUserShowArgs, prepare_azure_entra_user_show);
