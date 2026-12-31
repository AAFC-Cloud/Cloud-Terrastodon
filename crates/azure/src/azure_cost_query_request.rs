use crate::cost_management_http::COST_MANAGEMENT_API_VERSION;
use crate::cost_management_http::COST_MANAGEMENT_CACHE_TTL;
use crate::cost_management_http::cost_scope_cache_path;
use crate::cost_management_http::receive_cost_management_cached;
use crate::cost_management_http::validate_arm_collection_url;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureCostScope;
use cloud_terrastodon_azure_types::CostManagementQueryDefinition;
use cloud_terrastodon_azure_types::CostManagementQueryResult;
use cloud_terrastodon_azure_types::ManagementGroupId;
use cloud_terrastodon_azure_types::NameValidatable;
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
use cloud_terrastodon_rest::RestRequest;
use eyre::Context;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::borrow::Cow;
use std::collections::HashSet;
use url::Url;

/// Query costs under an explicit ARM scope or the selected tenant's root management group.
///
/// Official reference:
/// [Query - Usage (2023-11-01)](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01).
///
/// Follows `properties.nextLink` continuation pages by re-POSTing the query body,
/// retries throttled `429` / `retry-after` responses, and caches pages under the
/// selected scope so `--no-cache` or `.invalidate()` refreshes all cached queries
/// for that scope.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureCostQueryRequest<'a> {
    pub authentication: AzureBearerAuthenticationSelection,
    /// Target ARM scope. When `None`, defaults to the authenticated tenant's root management group.
    #[facet(default)]
    pub scope: Option<AzureCostScope>,
    pub query: Cow<'a, CostManagementQueryDefinition>,
}

impl AzureCostQueryRequest<'_> {
    /// Resolve the explicit scope, or fall back to the tenant root management group.
    ///
    /// The tenant root management group ID equals the tenant ID:
    /// <https://learn.microsoft.com/en-us/azure/governance/management-groups/overview#root-management-group-for-each-directory>.
    #[must_use]
    pub fn resolved_scope(&self) -> AzureCostScope {
        self.scope
            .clone()
            .unwrap_or(AzureCostScope::TenantRootManagementGroup(
                self.authentication.tenant_id,
            ))
    }
}

impl<'a> Arbitrary<'a> for AzureCostQueryRequest<'static> {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            authentication: u.arbitrary()?,
            scope: u.arbitrary()?,
            query: Cow::Owned(u.arbitrary()?),
        })
    }
}

impl HasCacheKey for AzureCostQueryRequest<'_> {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let scope = self.resolved_scope();
        let mut key = CacheKey::from_relative_path(
            cost_scope_cache_path(self.authentication.tenant_id, &scope).join("query"),
        )?;
        key.valid_for = COST_MANAGEMENT_CACHE_TTL;
        Ok(key)
    }
}

impl InvalidatesOwnCacheKey for AzureCostQueryRequest<'_> {}

impl Operation for AzureCostQueryRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Output = CostManagementQueryResult;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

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
            let scope = self.resolved_scope();
            if let AzureCostScope::ManagementGroup(group) = &scope {
                ManagementGroupId::validate_name(group.name())?;
            }

            let body = facet_json::to_string_pretty(self.query.as_ref())
                .wrap_err("Serializing Azure Cost Management query request")?;
            let query_hash = blake3::hash(body.as_bytes()).to_hex();

            let mut url = Url::parse("https://management.azure.com")
                .wrap_err("constructing Cost Management query endpoint")?;
            url.path_segments_mut()
                .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
                .extend(scope.arm_path_segments())
                .extend(["providers", "Microsoft.CostManagement", "query"]);
            url.query_pairs_mut()
                .append_pair("api-version", COST_MANAGEMENT_API_VERSION);

            let collection_path = url.path().to_owned();
            let page_cache = self
                .cache_key()?
                .join("rest/api-version")?
                .join(COST_MANAGEMENT_API_VERSION)?
                .join(query_hash.as_str())?
                .join("pages")?;

            let mut next_url = Some(url);
            let mut visited = HashSet::new();
            let mut combined: Option<CostManagementQueryResult> = None;

            while let Some(url) = next_url {
                executor.cancellation().bail_if_cancelled()?;
                validate_arm_collection_url(&url, &collection_path, "Cost Management query")?;
                ensure!(
                    visited.insert(url.clone()),
                    "Cost Management query pagination repeated a previously requested URL"
                );
                let page_key =
                    page_cache.join(blake3::hash(url.as_str().as_bytes()).to_hex().as_str())?;
                let request = RestRequest::from_method_and_url(Method::POST, url)?
                    .cancellation_safe()
                    .authentication(self.authentication.into())
                    .body(body.clone())
                    .cache(page_key);
                let page = receive_cost_management_cached::<
                    CostManagementQueryResult,
                    AzureCostQueryRequest<'static>,
                >(request, &executor)
                .await?;
                executor.cancellation().bail_if_cancelled()?;

                next_url = page
                    .properties
                    .next_link
                    .as_deref()
                    .map(str::trim)
                    .filter(|link| !link.is_empty())
                    .map(|link| {
                        Url::parse(link).wrap_err("parsing Cost Management query nextLink URL")
                    })
                    .transpose()?;

                match &mut combined {
                    Some(existing) => {
                        existing
                            .properties
                            .rows
                            .extend(page.properties.rows.iter().cloned());
                    }
                    None => {
                        combined = Some((*page).clone());
                    }
                }
            }

            let mut result = combined.ok_or_else(|| {
                eyre!("Cost Management query completed without returning a response page")
            })?;
            result.properties.next_link = None;
            Ok(result)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostQueryRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureCostQueryRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureCostQueryRequest<'static>);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureCostQueryRequest<'static>,
    name = "cost-query",
    cached
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_azure_types::SubscriptionId;
    use cloud_terrastodon_azure_types::uuid::Uuid;

    #[test]
    fn cache_keys_separate_scopes_and_default_to_tenant_root_mg() -> eyre::Result<()> {
        let authentication = test_authentication();
        let query = CostManagementQueryDefinition::new_cost_total_this_month()?;
        let default_req = AzureCostQueryRequest {
            authentication,
            scope: None,
            query: Cow::Borrowed(&query),
        };
        let explicit_root_req = AzureCostQueryRequest {
            authentication,
            scope: Some(AzureCostScope::TenantRootManagementGroup(
                authentication.tenant_id,
            )),
            query: Cow::Borrowed(&query),
        };
        let sub_req = AzureCostQueryRequest {
            authentication,
            scope: Some(AzureCostScope::Subscription(SubscriptionId::new(
                Uuid::nil(),
            ))),
            query: Cow::Borrowed(&query),
        };

        assert_eq!(
            default_req.cache_key()?.scope,
            explicit_root_req.cache_key()?.scope
        );
        assert_ne!(default_req.cache_key()?.scope, sub_req.cache_key()?.scope);
        Ok(())
    }
}
