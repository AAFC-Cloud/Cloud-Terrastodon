use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraGroup;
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

/// Fetch a Graph v1.0 [group](https://learn.microsoft.com/graph/api/group-get?view=graph-rest-1.0) by object ID.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraGroupGetRequest {
    pub group_id: EntraGroupId,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl EntraGroupGetRequest {
    fn url(&self) -> String {
        format!("https://graph.microsoft.com/v1.0/groups/{}", self.group_id)
    }
}

impl InvalidatesOwnCacheKey for EntraGroupGetRequest {}

impl HasCacheKey for EntraGroupGetRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "groups",
            self.authentication.tenant_id.to_string().as_str(),
            self.group_id.to_string().as_str(),
        ]))
    }
}

impl Operation for EntraGroupGetRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<EntraGroup>;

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
            debug!(
                tenant_id = %self.authentication.tenant_id,
                group_id = %self.group_id,
                "Fetching group by object id"
            );
            MicrosoftGraphHelper::new(self.url(), Some(self.cache_key()?), self.authentication)
                .fetch_one(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraGroupGetRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraGroupGetRequest);
cloud_terrastodon_registry::register_operation!(EntraGroupGetRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraGroupGetRequest,
    name = "entra-group-get",
    cached
);
