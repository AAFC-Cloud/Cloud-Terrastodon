use crate::cost_management_http::COST_MANAGEMENT_CACHE_TTL;
use crate::cost_management_http::cost_scope_cache_path;
use crate::cost_management_http::validate_arm_collection_url;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureCostAlert;
use cloud_terrastodon_azure_types::AzureCostAlertListResponse;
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

const COST_ALERTS_API_VERSION: &str = "2021-10-01";

/// List Azure Cost Management alerts for an explicit ARM scope or tenant root management group.
///
/// Official reference:
/// [Alerts - List (2021-10-01)](https://learn.microsoft.com/en-us/rest/api/cost-management/alerts/list?view=rest-cost-management-2021-10-01).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct AzureCostAlertListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    /// Target ARM scope. When `None`, defaults to the authenticated tenant's root management group.
    #[facet(default)]
    pub scope: Option<AzureCostScope>,
}

impl AzureCostAlertListRequest {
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

impl HasCacheKey for AzureCostAlertListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let scope = self.resolved_scope();
        let mut key = CacheKey::from_relative_path(
            cost_scope_cache_path(self.authentication.tenant_id, &scope).join("alerts/list"),
        )?;
        key.valid_for = COST_MANAGEMENT_CACHE_TTL;
        Ok(key)
    }
}

impl InvalidatesOwnCacheKey for AzureCostAlertListRequest {}

impl Operation for AzureCostAlertListRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureCostAlert>;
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
                .wrap_err("constructing Cost Management alerts endpoint")?;
            url.path_segments_mut()
                .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
                .extend(scope.arm_path_segments())
                .extend(["providers", "Microsoft.CostManagement", "alerts"]);
            url.query_pairs_mut()
                .append_pair("api-version", COST_ALERTS_API_VERSION);

            let collection_path = url.path().to_owned();
            let page_cache = self
                .cache_key()?
                .join("rest/api-version")?
                .join(COST_ALERTS_API_VERSION)?
                .join("pages")?;

            let mut next_url = Some(url);
            let mut visited = HashSet::new();
            let mut alerts = Vec::new();

            while let Some(url) = next_url {
                executor.cancellation().bail_if_cancelled()?;
                validate_arm_collection_url(&url, &collection_path, "Cost Management alerts")?;
                ensure!(
                    visited.insert(url.clone()),
                    "Cost Management alerts pagination repeated a previously requested URL"
                );
                let page_key =
                    page_cache.join(blake3::hash(url.as_str().as_bytes()).to_hex().as_str())?;
                let page = RestRequest::from_method_and_url(Method::GET, url)?
                    .authentication(self.authentication.into())
                    .cache(page_key)
                    .receive_cached::<AzureCostAlertListResponse>(
                        &executor,
                        CacheOperationOwner::of::<Self>(),
                    )
                    .await?;
                executor.cancellation().bail_if_cancelled()?;
                alerts.extend(page.value.iter().cloned());
                next_url = page
                    .next_link
                    .as_deref()
                    .map(str::trim)
                    .filter(|link| !link.is_empty())
                    .map(|link| {
                        Url::parse(link).wrap_err("parsing Cost Management alerts nextLink URL")
                    })
                    .transpose()?;
            }

            Ok(alerts)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureCostAlertListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureCostAlertListRequest);
cloud_terrastodon_registry::register_operation!(AzureCostAlertListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureCostAlertListRequest,
    name = "cost-alert-list",
    cached
);
