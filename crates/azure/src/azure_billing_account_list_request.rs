use crate::cost_management_http::COST_MANAGEMENT_CACHE_TTL;
use crate::cost_management_http::validate_arm_collection_url;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureBillingAccount;
use cloud_terrastodon_azure_types::AzureBillingAccountListResponse;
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
use std::path::PathBuf;
use url::Url;

const BILLING_ACCOUNTS_API_VERSION: &str = "2024-04-01";

/// List Azure Billing accounts accessible to the authenticated identity.
///
/// Official reference:
/// [Billing Accounts - List (2024-04-01)](https://learn.microsoft.com/en-us/rest/api/billing/billing-accounts/list?view=rest-billing-2024-04-01).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct AzureBillingAccountListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl HasCacheKey for AzureBillingAccountListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let mut key = CacheKey::from_relative_path(
            PathBuf::from("az/arm/tenant")
                .join(self.authentication.tenant_id.to_string())
                .join("billing/accounts/list"),
        )?;
        key.valid_for = COST_MANAGEMENT_CACHE_TTL;
        Ok(key)
    }
}

impl InvalidatesOwnCacheKey for AzureBillingAccountListRequest {}

impl Operation for AzureBillingAccountListRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureBillingAccount>;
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
            let mut url = Url::parse("https://management.azure.com")
                .wrap_err("constructing Azure Billing accounts endpoint")?;
            url.path_segments_mut()
                .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
                .extend(["providers", "Microsoft.Billing", "billingAccounts"]);
            url.query_pairs_mut()
                .append_pair("api-version", BILLING_ACCOUNTS_API_VERSION);

            let collection_path = url.path().to_owned();
            let page_cache = self
                .cache_key()?
                .join("rest/api-version")?
                .join(BILLING_ACCOUNTS_API_VERSION)?
                .join("pages")?;

            let mut next_url = Some(url);
            let mut visited = HashSet::new();
            let mut accounts = Vec::new();

            while let Some(url) = next_url {
                executor.cancellation().bail_if_cancelled()?;
                validate_arm_collection_url(&url, &collection_path, "Billing accounts")?;
                ensure!(
                    visited.insert(url.clone()),
                    "Billing accounts pagination repeated a previously requested URL"
                );
                let page_key =
                    page_cache.join(blake3::hash(url.as_str().as_bytes()).to_hex().as_str())?;
                let page = RestRequest::from_method_and_url(Method::GET, url)?
                    .authentication(self.authentication.into())
                    .cache(page_key)
                    .receive_cached::<AzureBillingAccountListResponse>(
                        &executor,
                        CacheOperationOwner::of::<Self>(),
                    )
                    .await?;
                executor.cancellation().bail_if_cancelled()?;
                accounts.extend(page.value.iter().cloned());
                next_url = page
                    .next_link
                    .as_deref()
                    .map(str::trim)
                    .filter(|link| !link.is_empty())
                    .map(|link| Url::parse(link).wrap_err("parsing Billing accounts nextLink URL"))
                    .transpose()?;
            }

            Ok(accounts)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBillingAccountListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingAccountListRequest);
cloud_terrastodon_registry::register_operation!(AzureBillingAccountListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureBillingAccountListRequest,
    name = "billing-account-list",
    cached
);
