use crate::cost_management_http::COST_MANAGEMENT_CACHE_TTL;
use crate::cost_management_http::cost_scope_cache_path;
use crate::cost_management_http::validate_arm_collection_url;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureBudget;
use cloud_terrastodon_azure_types::AzureBudgetListResponse;
use cloud_terrastodon_azure_types::AzureCostScope;
use cloud_terrastodon_azure_types::ManagementGroupId;
use cloud_terrastodon_azure_types::NameValidatable;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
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
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::collections::HashSet;
use url::Url;

const BUDGETS_API_VERSION: &str = "2023-05-01";

/// List Azure Consumption budgets for an explicit ARM scope or tenant root management group.
///
/// Official reference:
/// [Budgets - List (2023-05-01)](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct AzureBudgetListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    /// Target ARM scope. When `None`, defaults to the authenticated tenant's root management group.
    #[facet(default)]
    pub scope: Option<AzureCostScope>,
}

impl AzureBudgetListRequest {
    /// Resolve the explicit scope, or fall back to the tenant root management group.
    #[must_use]
    pub fn resolved_scope(&self) -> AzureCostScope {
        self.scope
            .clone()
            .unwrap_or(AzureCostScope::TenantRootManagementGroup(
                self.authentication.tenant_id,
            ))
    }
}

impl HasCacheKey for AzureBudgetListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let scope = self.resolved_scope();
        let mut key = CacheKey::from_relative_path(
            cost_scope_cache_path(self.authentication.tenant_id, &scope).join("budgets/list"),
        )?;
        key.valid_for = COST_MANAGEMENT_CACHE_TTL;
        Ok(key)
    }
}

impl InvalidatesOwnCacheKey for AzureBudgetListRequest {}

impl Operation for AzureBudgetListRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureBudget>;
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
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let scope = self.resolved_scope();
            if let AzureCostScope::ManagementGroup(group) = &scope {
                ManagementGroupId::validate_name(group.name())?;
            }

            let mut url = Url::parse("https://management.azure.com")
                .wrap_err("constructing Consumption budgets list endpoint")?;
            url.path_segments_mut()
                .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
                .extend(scope.arm_path_segments())
                .extend(["providers", "Microsoft.Consumption", "budgets"]);
            url.query_pairs_mut()
                .append_pair("api-version", BUDGETS_API_VERSION);

            let collection_path = url.path().to_owned();
            let page_cache = self
                .cache_key()?
                .join("rest/api-version")?
                .join(BUDGETS_API_VERSION)?
                .join("pages")?;

            let mut next_url = Some(url);
            let mut visited = HashSet::new();
            let mut budgets = Vec::new();

            while let Some(url) = next_url {
                executor.cancellation().bail_if_cancelled()?;
                validate_arm_collection_url(&url, &collection_path, "Consumption budgets")?;
                ensure!(
                    visited.insert(url.clone()),
                    "Consumption budgets pagination repeated a previously requested URL"
                );
                let page_key =
                    page_cache.join(blake3::hash(url.as_str().as_bytes()).to_hex().as_str())?;
                let page = RestRequest::from_method_and_url(Method::GET, url)?
                    .authentication(self.authentication.into())
                    .cache(page_key)
                    .receive_cached::<AzureBudgetListResponse>(
                        &executor,
                        CacheOperationOwner::of::<Self>(),
                    )
                    .await?;
                executor.cancellation().bail_if_cancelled()?;
                budgets.extend(page.value.iter().cloned());
                next_url = page
                    .next_link
                    .as_deref()
                    .map(str::trim)
                    .filter(|link| !link.is_empty())
                    .map(|link| {
                        Url::parse(link).wrap_err("parsing Consumption budgets nextLink URL")
                    })
                    .transpose()?;
            }

            Ok(budgets)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBudgetListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureBudgetListRequest);
cloud_terrastodon_registry::register_operation!(AzureBudgetListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureBudgetListRequest,
    name = "budget-list",
    cached
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_azure_types::AzureResourceGroupId;
    use cloud_terrastodon_azure_types::AzureResourceGroupName;
    use cloud_terrastodon_azure_types::Slug;
    use cloud_terrastodon_azure_types::SubscriptionId;
    use cloud_terrastodon_azure_types::uuid::Uuid;

    #[test]
    fn budget_cache_keys_isolate_subscriptions_and_resource_groups() -> eyre::Result<()> {
        let authentication = test_authentication();
        let sub = SubscriptionId::new(Uuid::nil());
        let sub_key = AzureBudgetListRequest {
            authentication,
            scope: Some(AzureCostScope::Subscription(sub)),
        }
        .cache_key()?
        .scope;
        let rg_key = AzureBudgetListRequest {
            authentication,
            scope: Some(AzureCostScope::ResourceGroup(AzureResourceGroupId::new(
                sub,
                AzureResourceGroupName::try_new("App-RG")?,
            ))),
        }
        .cache_key()?
        .scope;

        assert_ne!(sub_key, rg_key);
        assert!(!sub_key.starts_with(&rg_key));
        assert!(!rg_key.starts_with(&sub_key));
        Ok(())
    }
}
