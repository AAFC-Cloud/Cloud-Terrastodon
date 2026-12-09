use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUserListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionEvent;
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

/// List Entra (Azure AD) users.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraUserListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Refresh the cached user list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureEntraUserListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <EntraUserListRequest as ExecutableRequest>::Output;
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
            [action_subspace_ref::<EntraUserListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            info!("Fetching users");
            let authentication = self.authentication.resolve(&executor).await?;
            EntraUserListRequest { authentication }
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .observe(|event| {
                    if let ExecutionEvent::Progress(progress) = event {
                        info!(
                            total = ?progress.total,
                            accumulated = progress.accumulated,
                            received_this_page = progress.received_this_page,
                            time_remaining = %humantime::format_duration(progress.time_remaining),
                            "Fetched Entra users page"
                        );
                    }
                })
                .await
        })
    }
}

impl AzureEntraUserListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_user_list(
    args: &mut AzureEntraUserListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraUserListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraUserListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraUserListArgs,
    prepare_entra_user_list
);
