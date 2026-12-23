use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraDirectoryObject;
use cloud_terrastodon_azure_types::EntraGroupId;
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
use tracing::debug;

/// List a group's direct owners as shallow Microsoft Graph directory objects.
///
/// Follows every `@odata.nextLink` beneath this tenant/group's invalidatable
/// cache key. Optional names retain limited-information responses. Graph v1.0
/// [list owners](https://learn.microsoft.com/en-us/graph/api/group-list-owners?view=graph-rest-1.0)
/// can omit service principals, so pagination alone does not prove completeness.
#[derive(Arbitrary, Facet)]
pub struct EntraGroupOwnerListRequest {
    pub group_id: EntraGroupId,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for EntraGroupOwnerListRequest {}

impl HasCacheKey for EntraGroupOwnerListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "v1.0",
            "GET",
            "tenants",
            self.authentication.tenant_id.to_string().as_str(),
            "groups",
            self.group_id.to_string().as_str(),
            "owners",
            "directory_objects",
        ]))
    }
}

impl Operation for EntraGroupOwnerListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EntraDirectoryObject>>;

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
            debug!(tenant_id = %self.authentication.tenant_id, group_id = %self.group_id, "Fetching group owners");
            let query = MicrosoftGraphHelper::new(
                format!(
                    "https://graph.microsoft.com/v1.0/groups/{}/owners",
                    self.group_id
                ),
                Some(self.cache_key()?),
                self.authentication,
            );
            let owners = query.fetch_all::<EntraDirectoryObject>(&executor).await?;
            debug!("Found {} owners for group {}", owners.len(), self.group_id);
            Ok(owners)
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraGroupOwnerListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraGroupOwnerListRequest);
cloud_terrastodon_registry::register_operation!(EntraGroupOwnerListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraGroupOwnerListRequest,
    name = "entra-group-owner-list",
    cached
);
