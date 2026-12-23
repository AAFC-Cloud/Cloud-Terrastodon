use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::UnifiedRoleDefinitionCollection;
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

/// Fetch all Entra role assignments.
///
/// Not to be confused with Azure RBAC role assignments.
#[derive(Arbitrary, Facet)]
pub struct EntraUnifiedRoleDefinitionListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for EntraUnifiedRoleDefinitionListRequest {}

impl HasCacheKey for EntraUnifiedRoleDefinitionListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "unified_role_definitions",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for EntraUnifiedRoleDefinitionListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = UnifiedRoleDefinitionCollection;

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
            let url = "https://graph.microsoft.com/beta/roleManagement/directory/roleDefinitions"; // ?$top=500
            let query =
                MicrosoftGraphHelper::new(url, Some(self.cache_key()?), self.authentication);
            query
                .fetch_all(&executor)
                .await
                .map(UnifiedRoleDefinitionCollection::new)
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraUnifiedRoleDefinitionListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraUnifiedRoleDefinitionListRequest);
cloud_terrastodon_registry::register_arbitrary!(UnifiedRoleDefinitionCollection);
cloud_terrastodon_registry::register_operation!(EntraUnifiedRoleDefinitionListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraUnifiedRoleDefinitionListRequest,
    name = "unified-role-definition-list",
    cached
);
