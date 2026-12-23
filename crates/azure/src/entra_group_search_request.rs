use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraGroup;
use cloud_terrastodon_azure_types::EntraGroupId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheScope;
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
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// Find Microsoft Graph v1.0 [groups](https://learn.microsoft.com/graph/api/group-list?view=graph-rest-1.0)
/// by exact object ID or [tokenized display-name search](https://learn.microsoft.com/graph/search-query-parameter#use-search-on-directory-object-collections).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraGroupSearchRequest {
    pub search_term: String,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for EntraGroupSearchRequest {}

impl HasCacheKey for EntraGroupSearchRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let tenant = self.authentication.tenant_id.to_string();
        let search = blake3::hash(self.search_term.trim().as_bytes()).to_hex();
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "ms",
                "graph",
                "GET",
                "groups",
                "search",
                &tenant,
                search.as_str(),
            ])?,
            valid_for: Duration::from_secs(60),
        })
    }
}

impl Operation for EntraGroupSearchRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EntraGroup>>;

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
            let search_term = self.search_term.trim();
            if search_term.is_empty() {
                return eyre::Ok(Vec::new());
            }
            let cache_key = Some(self.cache_key()?);
            let mut url = Url::parse("https://graph.microsoft.com/v1.0/groups")?;
            let graph = match search_term.parse::<EntraGroupId>() {
                Ok(id) => {
                    url.query_pairs_mut()
                        .append_pair("$filter", &format!("id eq '{id}'"));
                    MicrosoftGraphHelper::new(url, cache_key, self.authentication)
                }
                Err(_) => MicrosoftGraphHelper::for_display_name_search(
                    url,
                    search_term,
                    cache_key,
                    self.authentication,
                )?,
            };
            graph.fetch_all(&executor).await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraGroupSearchRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraGroupSearchRequest);
cloud_terrastodon_registry::register_operation!(EntraGroupSearchRequest);
