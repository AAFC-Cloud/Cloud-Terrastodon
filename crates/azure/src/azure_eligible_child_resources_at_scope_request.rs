use crate::FetchChildrenBehaviour;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EligibleChildResource;
use cloud_terrastodon_azure_types::EligibleChildResourceListResponse;
use cloud_terrastodon_azure_types::Scope;
use cloud_terrastodon_azure_types::ScopeImpl;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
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
use cloud_terrastodon_rest::RestRequest;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use std::time::Duration;

/// List eligible children of one ARM scope.
/// [Authorization 2020-10-01](https://learn.microsoft.com/rest/api/authorization/eligible-child-resources/get?view=rest-authorization-2020-10-01).
#[derive(Arbitrary, Facet)]
pub struct AzureEligibleChildResourcesAtScopeRequest {
    pub scope: ScopeImpl,
    pub behaviour: FetchChildrenBehaviour,
    pub authentication: AzureBearerAuthenticationSelection,
}
impl HasCacheKey for AzureEligibleChildResourcesAtScopeRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let mut components = vec![
            "az".to_string(),
            "rest".to_string(),
            "GET".to_string(),
            "eligibleChildResources".to_string(),
        ];
        components.extend(
            self.scope
                .expanded_form()
                .split('/')
                .filter(|component| !component.is_empty())
                .map(str::to_owned),
        );
        Ok(CacheKey {
            scope: CacheScope::try_from_components(components)?,
            valid_for: Duration::MAX,
        })
    }
}
impl InvalidatesOwnCacheKey for AzureEligibleChildResourcesAtScopeRequest {}
impl Operation for AzureEligibleChildResourcesAtScopeRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EligibleChildResource>>;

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
            let mut next_url = Some(url::Url::parse(&format!(
                "https://management.azure.com{}/providers/Microsoft.Authorization/eligibleChildResources?api-version=2020-10-01",
                self.scope.expanded_form()
            ))?);
            if self.behaviour == FetchChildrenBehaviour::GetAllChildren
                && let Some(url) = next_url.as_mut()
            {
                url.query_pairs_mut().append_pair("getAllChildren", "true");
            }
            let mut page_index = 0;
            let mut resources = Vec::new();
            while let Some(url) = next_url.take() {
                executor.cancellation().bail_if_cancelled()?;
                let page = RestRequest::from_method_and_url(http::Method::GET, url)?
                    .authentication(self.authentication.into())
                    .cache(self.cache_key()?.join(page_index.to_string())?)
                    .receive_cached::<EligibleChildResourceListResponse>(
                        &executor,
                        CacheOperationOwner::of::<AzureEligibleChildResourcesAtScopeRequest>(),
                    )
                    .await?;
                resources.extend(page.value.iter().cloned());
                next_url = page.next_link.clone();
                page_index += 1;
            }
            Ok(resources)
        })
    }
}
cloud_terrastodon_registry::register_thing!(AzureEligibleChildResourcesAtScopeRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureEligibleChildResourcesAtScopeRequest);
cloud_terrastodon_registry::register_operation!(AzureEligibleChildResourcesAtScopeRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureEligibleChildResourcesAtScopeRequest,
    name = "eligible-child-resources-at-scope",
    cached
);
