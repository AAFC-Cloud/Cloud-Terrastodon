use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraUnifiedRoleDefinitionsAndAssignmentsListRequest;
use cloud_terrastodon_azure::UnifiedRoleAssignment;
use cloud_terrastodon_azure::UnifiedRoleDefinition;
use cloud_terrastodon_azure::UnifiedRoleDefinitionsAndAssignmentsIterTools;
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

/// List directory role assignments made directly to an Entra group.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupRoleAssignmentsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Entra group object ID.
    #[facet(figue::named, proxy = String)]
    pub group_id: EntraGroupId,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraGroupRoleAssignmentsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureEntraGroupRoleAssignmentsArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<(UnifiedRoleAssignment, UnifiedRoleDefinition)>;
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
                EntraUnifiedRoleDefinitionsAndAssignmentsListRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            let directory_roles =
                EntraUnifiedRoleDefinitionsAndAssignmentsListRequest { authentication }
                    .execute(&executor)
                    .with_invalidation(self.no_cache)
                    .await?;
            let group_roles = directory_roles
                .iter_role_assignments()
                .filter_principal(&self.group_id)
                .map(|(assignment, definition)| (assignment.clone(), definition.clone()))
                .collect::<Vec<_>>();

            Ok(group_roles)
        })
    }
}

async fn prepare_entra_group_role_assignments(
    args: &mut AzureEntraGroupRoleAssignmentsArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraGroupRoleAssignmentsArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraGroupRoleAssignmentsArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraGroupRoleAssignmentsArgs,
    prepare_entra_group_role_assignments
);
