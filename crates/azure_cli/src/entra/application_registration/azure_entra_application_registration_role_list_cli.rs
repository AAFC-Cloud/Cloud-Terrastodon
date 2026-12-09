use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationClientId;
use cloud_terrastodon_azure::EntraApplicationRoleListRequest;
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

/// List app roles and resource-specific application permissions for an app id.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationRoleListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Application (client) id of the resource service principal.
    #[facet(figue::positional)]
    pub application_id: EntraApplicationClientId,
}

impl AzureEntraApplicationRegistrationRoleListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureEntraApplicationRegistrationRoleListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <EntraApplicationRoleListRequest as ExecutableRequest>::Output;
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
            [action_subspace_ref::<EntraApplicationRoleListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            let tenant_id = authentication.tenant_id;
            info!(
                %tenant_id,
                application_id = %self.application_id,
                "Fetching application roles"
            );
            EntraApplicationRoleListRequest {
                authentication,
                application_id: self.application_id,
            }
            .execute(&executor)
            .await
        })
    }
}

async fn prepare_entra_application_registration_role_list(
    args: &mut AzureEntraApplicationRegistrationRoleListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraApplicationRegistrationRoleListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraApplicationRegistrationRoleListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraApplicationRegistrationRoleListArgs,
    prepare_entra_application_registration_role_list
);
