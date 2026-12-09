use crate::MicrosoftGraphHelper;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraPrincipalId;
use cloud_terrastodon_azure_types::GovernanceRoleAssignment;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;
use std::sync::Arc;

/// Query the existing Graph privileged-access governance assignment surface.
/// See the [Azure CLI compatibility discussion](https://github.com/Azure/azure-cli/issues/28854).
#[derive(Debug, Facet)]
pub struct AzureGovernanceRoleAssignmentListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub principal_id: EntraPrincipalId,
}

impl HasCacheKey for AzureGovernanceRoleAssignmentListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms".to_owned(),
            "graph".to_owned(),
            "GET".to_owned(),
            "governance_role_assignments".to_owned(),
            self.authentication.tenant_id.to_string(),
            self.principal_id.to_string(),
        ]))
    }
}
impl InvalidatesOwnCacheKey for AzureGovernanceRoleAssignmentListRequest {}

impl Operation for AzureGovernanceRoleAssignmentListRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<GovernanceRoleAssignment>>;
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
                "https://graph.microsoft.com/beta/privilegedAccess/aadroles/roleAssignments?$expand=linkedEligibleRoleAssignment,subject,roleDefinition($expand=resource)&$filter=(subject/id eq '{}')",
                self.principal_id
            );
            MicrosoftGraphHelper::new(url, Some(self.cache_key()?), self.authentication)
                .fetch_all(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureGovernanceRoleAssignmentListRequest);
cloud_terrastodon_registry::register_operation!(AzureGovernanceRoleAssignmentListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureGovernanceRoleAssignmentListRequest,
    name = "governance-role-assignment-list",
    cached
);
