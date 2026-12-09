use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUserSearchRequest;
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

/// Search Entra (Azure AD) users by name, email address, or user principal name.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraUserSearchArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Search text. The default matches the beginning of user name fields.
    #[facet(figue::positional)]
    pub search_term: String,

    /// Match the full display name or a user object ID.
    #[facet(figue::named, default)]
    pub exact_display_name: bool,

    /// Fetch fresh search results.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureEntraUserSearchArgs {
    type Subspace = SingleActionSubspace;
    type Output = <EntraUserSearchRequest as ExecutableRequest>::Output;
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
            [action_subspace_ref::<EntraUserSearchRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(tenant_id = %authentication.tenant_id, search_term = %self.search_term, "Searching Entra users");
            EntraUserSearchRequest {
                exact_display_name: self.exact_display_name,
                search_term: self.search_term,
                authentication,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureEntraUserSearchArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_user_search(
    args: &mut AzureEntraUserSearchArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraUserSearchArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraUserSearchArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraUserSearchArgs,
    prepare_entra_user_search
);
