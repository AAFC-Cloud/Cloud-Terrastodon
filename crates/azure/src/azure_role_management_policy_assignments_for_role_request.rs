use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::RoleDefinitionId;
use cloud_terrastodon_azure_types::RoleManagementPolicyAssignment;
use cloud_terrastodon_azure_types::RoleManagementPolicyAssignmentListResponse;
use cloud_terrastodon_azure_types::Scope;
use cloud_terrastodon_azure_types::ScopeImpl;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_hcl_types::Sanitizable;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Arbitrary, Facet)]
pub struct AzureRoleManagementPolicyAssignmentsForRoleRequest<T: Scope + Send + 'static> {
    pub authentication: AzureBearerAuthenticationSelection,
    pub scope: T,
    pub role_definition_id: RoleDefinitionId,
}

impl<T: Scope + Send + 'static> InvalidatesOwnCacheKey
    for AzureRoleManagementPolicyAssignmentsForRoleRequest<T>
{
}

impl<T: Scope + Send + 'static> HasCacheKey
    for AzureRoleManagementPolicyAssignmentsForRoleRequest<T>
{
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "rest",
            "GET",
            self.scope.expanded_form().sanitize().as_ref(),
            "roleManagementPolicyAssignments",
            "roleDefinitionId",
            self.role_definition_id.short_form().as_ref(),
        ]))
    }
}

impl<T: Scope + Facet<'static> + Send + 'static> Operation
    for AzureRoleManagementPolicyAssignmentsForRoleRequest<T>
{
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<RoleManagementPolicyAssignment>>;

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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let url = format!(
                "https://management.azure.com/{}/providers/Microsoft.Authorization/roleManagementPolicyAssignments?api-version=2020-10-01&$filter=roleDefinitionId+eq+%27{}%27",
                self.scope.expanded_form(),
                self.role_definition_id.expanded_form()
            );

            let request = RestRequest::new(http::Method::GET, &url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?);
            let mut result: Result<Arc<RoleManagementPolicyAssignmentListResponse>, _> = request
                .clone()
                .receive_cached(
                    &executor,
                    CacheOperationOwner::of::<
                        AzureRoleManagementPolicyAssignmentsForRoleRequest<ScopeImpl>,
                    >(),
                )
                .await;
            if result.is_err() {
                executor.cancellation().bail_if_cancelled()?;
                // single retry - sometimes this returns a gateway error
                result = request
                    .receive_cached(
                        &executor,
                        CacheOperationOwner::of::<
                            AzureRoleManagementPolicyAssignmentsForRoleRequest<ScopeImpl>,
                        >(),
                    )
                    .await;
            }
            Ok(result?.value.clone())
        })
    }
}

cloud_terrastodon_registry::register_thing!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ResourceId>
);
cloud_terrastodon_registry::register_arbitrary!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ResourceId>
);
cloud_terrastodon_registry::register_operation!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ResourceId>
);
cloud_terrastodon_registry::register_thing!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ScopeImpl>
);
cloud_terrastodon_registry::register_arbitrary!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ScopeImpl>
);
cloud_terrastodon_registry::register_operation!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ScopeImpl>
);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureRoleManagementPolicyAssignmentsForRoleRequest<cloud_terrastodon_azure_types::ScopeImpl>,
    name = "role-management-policy-assignments-for-role",
    cached
);
