use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUnifiedRoleAssignmentListRequest;
use cloud_terrastodon_azure::UnifiedRoleAssignment;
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

/// Arguments for listing Entra role assignments.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraRoleAssignmentListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl Operation for AzureEntraRoleAssignmentListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<UnifiedRoleAssignment>>;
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
                action_subspace_ref::<EntraUnifiedRoleAssignmentListRequest>(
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
            info!(tenant_id = %authentication.tenant_id, "Fetching Entra role assignments");
            let mut role_assignments = EntraUnifiedRoleAssignmentListRequest { authentication }
                .execute(&executor)
                .await?;
            role_assignments.sort_unstable_by_key(|assignment| assignment.id.to_string());
            Ok(role_assignments)
        })
    }
}

impl AzureEntraRoleAssignmentListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_role_assignment_list(
    args: &mut AzureEntraRoleAssignmentListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraRoleAssignmentListArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraRoleAssignmentListArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraRoleAssignmentListArgs,
    prepare_entra_role_assignment_list
);
