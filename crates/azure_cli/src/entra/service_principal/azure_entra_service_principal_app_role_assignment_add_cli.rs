use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraAppRoleAssignment;
use cloud_terrastodon_azure::EntraServicePrincipalAppRoleAssignmentAddRequest;
use cloud_terrastodon_azure::EntraServicePrincipalApplicationRoleId;
use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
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

/// Grant an application permission to a client service principal.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraServicePrincipalAppRoleAssignmentAddArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Client service principal object ID.
    #[facet(figue::named, proxy = String)]
    pub service_principal_id: EntraServicePrincipalObjectId,

    /// Object ID of the resource service principal that exposes the permission.
    #[facet(figue::named, proxy = String)]
    pub resource_id: EntraServicePrincipalObjectId,

    /// Role ID from the resource service principal's app-role-catalogue.
    #[facet(figue::named, proxy = String)]
    pub app_role_id: EntraServicePrincipalApplicationRoleId,
}

impl Operation for AzureEntraServicePrincipalAppRoleAssignmentAddArgs {
    type Subspace = SingleActionSubspace;
    type Output = EntraAppRoleAssignment;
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
            [action_subspace_ref::<
                EntraServicePrincipalAppRoleAssignmentAddRequest,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            EntraServicePrincipalAppRoleAssignmentAddRequest {
                authentication,
                service_principal_id: self.service_principal_id,
                resource_id: self.resource_id,
                app_role_id: self.app_role_id,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureEntraServicePrincipalAppRoleAssignmentAddArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_service_principal_app_role_assignment_add(
    args: &mut AzureEntraServicePrincipalAppRoleAssignmentAddArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraServicePrincipalAppRoleAssignmentAddArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraServicePrincipalAppRoleAssignmentAddArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraServicePrincipalAppRoleAssignmentAddArgs,
    prepare_entra_service_principal_app_role_assignment_add
);
