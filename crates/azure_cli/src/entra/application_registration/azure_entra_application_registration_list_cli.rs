use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationRegistrationListRequest;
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

/// List Entra (Azure AD) application registrations.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Refresh the cached application registration list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraApplicationRegistrationListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureEntraApplicationRegistrationListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <EntraApplicationRegistrationListRequest as ExecutableRequest>::Output;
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
                action_subspace_ref::<EntraApplicationRegistrationListRequest>(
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
            info!(tenant_id = %authentication.tenant_id, "Fetching application registrations");
            EntraApplicationRegistrationListRequest { authentication }
                .execute(&executor)
                .with_invalidation(self.no_cache)
                .await
        })
    }
}

async fn prepare_entra_application_registration_list(
    args: &mut AzureEntraApplicationRegistrationListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraApplicationRegistrationListArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraApplicationRegistrationListArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraApplicationRegistrationListArgs,
    prepare_entra_application_registration_list
);
