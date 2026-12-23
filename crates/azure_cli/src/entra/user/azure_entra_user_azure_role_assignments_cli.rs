use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUserAzureRoleAssignmentListRequest;
use cloud_terrastodon_azure::EntraUserId;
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
use tracing::warn;

/// List direct and group-based Azure RBAC assignments for an Entra user.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraUserAzureRoleAssignmentsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Entra user object ID.
    #[facet(figue::named, proxy = String)]
    pub user_id: EntraUserId,

    /// Fetch fresh role assignments, role definitions, and group memberships.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureEntraUserAzureRoleAssignmentsArgs {
    type Subspace = SingleActionSubspace;
    type Output = <EntraUserAzureRoleAssignmentListRequest as Operation>::Output;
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
                action_subspace_ref::<EntraUserAzureRoleAssignmentListRequest>(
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
            let report = EntraUserAzureRoleAssignmentListRequest {
                authentication,
                user_id: self.user_id,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            if let Some(failure) = &report.membership_failure {
                warn!(error = %failure.report, "Group memberships could not be loaded. Showing direct assignments.");
            }
            Ok(report)
        })
    }
}

impl AzureEntraUserAzureRoleAssignmentsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_user_azure_role_assignments(
    args: &mut AzureEntraUserAzureRoleAssignmentsArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraUserAzureRoleAssignmentsArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraUserAzureRoleAssignmentsArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraUserAzureRoleAssignmentsArgs,
    prepare_entra_user_azure_role_assignments
);
