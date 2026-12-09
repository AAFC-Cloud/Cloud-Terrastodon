use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationAzureRoleAssignmentListRequest;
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
use facet::Facet;
use facet::Shape;
use tracing::warn;

/// List direct and group-based Azure RBAC assignments for an Entra application registration.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Application registration directory object ID.
    #[facet(figue::named, proxy = String)]
    pub application_object_id: EntraApplicationObjectId,

    /// Fetch fresh role assignments, group memberships, and application identity.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs {
    type Subspace = SingleActionSubspace;
    type Output =
        <EntraApplicationRegistrationAzureRoleAssignmentListRequest as ExecutableRequest>::Output;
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
                EntraApplicationRegistrationAzureRoleAssignmentListRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            let report = EntraApplicationRegistrationAzureRoleAssignmentListRequest {
                authentication,
                application_object_id: self.application_object_id,
                refresh: self.no_cache,
            }
            .execute(&executor)
            .await?;
            if let Some(failure) = &report.roles.membership_failure {
                warn!(error = %failure.report, "Group memberships could not be loaded. Showing direct assignments.");
            }
            Ok(report)
        })
    }
}

async fn prepare_entra_application_registration_azure_role_assignments(
    args: &mut AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(
    AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs
);
cloud_terrastodon_registry::register_operation!(
    AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs,
    prepare_entra_application_registration_azure_role_assignments
);
