use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraAppRoleAssignment;
use cloud_terrastodon_azure_types::EntraServicePrincipalObjectId;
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

/// List [application permissions granted to a service principal](https://learn.microsoft.com/graph/api/serviceprincipal-list-approleassignments?view=graph-rest-1.0).
///
/// These are outbound, app-only permissions granted to the client service
/// principal. The read supports Graph scopes such as `Application.Read.All`
/// and `Directory.Read.All`.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraServicePrincipalAppRoleAssignmentListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub service_principal_id: EntraServicePrincipalObjectId,
}

impl InvalidatesOwnCacheKey for EntraServicePrincipalAppRoleAssignmentListRequest {}

impl HasCacheKey for EntraServicePrincipalAppRoleAssignmentListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "service-principals",
            self.authentication.tenant_id.to_string().as_str(),
            self.service_principal_id.to_string().as_str(),
            "app-role-assignments",
        ]))
    }
}

impl Operation for EntraServicePrincipalAppRoleAssignmentListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EntraAppRoleAssignment>>;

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
                "https://graph.microsoft.com/v1.0/servicePrincipals/{}/appRoleAssignments",
                self.service_principal_id
            );
            MicrosoftGraphHelper::new(url, Some(self.cache_key()?), self.authentication)
                .fetch_all(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalAppRoleAssignmentListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalAppRoleAssignmentListRequest);
cloud_terrastodon_registry::register_operation!(EntraServicePrincipalAppRoleAssignmentListRequest);
