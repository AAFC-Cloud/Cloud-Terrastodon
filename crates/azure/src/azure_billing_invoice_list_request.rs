use crate::cost_management_http::COST_MANAGEMENT_CACHE_TTL;
use crate::cost_management_http::validate_arm_collection_url;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureBillingInvoice;
use cloud_terrastodon_azure_types::AzureBillingInvoiceListResponse;
use cloud_terrastodon_azure_types::AzureBillingInvoiceScope;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestHttpError;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use http::Method;
use http::StatusCode;
use jiff::civil::Date;
use std::collections::HashSet;
use std::path::PathBuf;
use url::Url;

const BILLING_INVOICES_API_VERSION: &str = "2024-04-01";
const BILLING_INVOICES_LEGACY_SUBSCRIPTION_API_VERSION: &str = "2020-05-01";

/// List Azure Billing invoices for a billing account or subscription.
///
/// Official references:
/// - [Invoices - List By Billing Account (2024-04-01)](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-account?view=rest-billing-2024-04-01)
/// - [Invoices - List By Billing Subscription (2024-04-01)](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-subscription?view=rest-billing-2024-04-01)
///
/// For subscription scopes, this request first queries the `2024-04-01`
/// `/providers/Microsoft.Billing/billingAccounts/default/billingSubscriptions/{sub}/invoices`
/// endpoint (used by MCA/MPA subscriptions) and falls back to the `2020-05-01`
/// `/subscriptions/{sub}/providers/Microsoft.Billing/invoices` route when Azure
/// returns HTTP `400` or `404` for legacy MOSP/Pay-As-You-Go subscriptions.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureBillingInvoiceListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub scope: AzureBillingInvoiceScope,
    #[facet(default)]
    pub period_start_date: Option<Date>,
    #[facet(default)]
    pub period_end_date: Option<Date>,
}

impl<'a> Arbitrary<'a> for AzureBillingInvoiceListRequest {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let period_start_date = if u.arbitrary()? {
            Some(
                Date::new(2026, u.int_in_range(1..=6)?, 1)
                    .map_err(|_| arbitrary::Error::IncorrectFormat)?,
            )
        } else {
            None
        };
        let period_end_date = if period_start_date.is_some() {
            Some(
                Date::new(2026, u.int_in_range(7..=12)?, 28)
                    .map_err(|_| arbitrary::Error::IncorrectFormat)?,
            )
        } else {
            None
        };
        Ok(Self {
            authentication: u.arbitrary()?,
            scope: u.arbitrary()?,
            period_start_date,
            period_end_date,
        })
    }
}

impl HasCacheKey for AzureBillingInvoiceListRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        let mut path = PathBuf::from("az/arm/tenant")
            .join(self.authentication.tenant_id.to_string())
            .join("billing");
        match &self.scope {
            AzureBillingInvoiceScope::BillingAccount(account) => {
                path.push("accounts");
                path.push(sanitize_windows_path_component(
                    &account.trim().to_ascii_lowercase(),
                ));
            }
            AzureBillingInvoiceScope::Subscription(subscription_id) => {
                path.push("subscriptions");
                path.push(subscription_id.to_string());
            }
        }
        let mut key = CacheKey::from_relative_path(path.join("invoices/list"))?;
        key.valid_for = COST_MANAGEMENT_CACHE_TTL;
        Ok(key)
    }
}

impl InvalidatesOwnCacheKey for AzureBillingInvoiceListRequest {}

impl AzureBillingInvoiceListRequest {
    fn validate_inputs(&self) -> Result<()> {
        if let AzureBillingInvoiceScope::BillingAccount(account) = &self.scope {
            let trimmed = account.trim();
            ensure!(
                !trimmed.is_empty(),
                "billing account name must not be empty"
            );
            ensure!(
                !trimmed.contains('/')
                    && !trimmed.contains('\\')
                    && trimmed != "."
                    && trimmed != "..",
                "billing account name must be a single path segment"
            );
        }
        if let (Some(start), Some(end)) = (self.period_start_date, self.period_end_date) {
            ensure!(
                start <= end,
                "invoice period start date ({start}) must be on or before end date ({end})"
            );
        }
        Ok(())
    }

    async fn fetch_pages(
        &self,
        initial_url: Url,
        api_version: &str,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<AzureBillingInvoice>> {
        let collection_path = initial_url.path().to_owned();
        let page_cache = self
            .cache_key()?
            .join("rest/api-version")?
            .join(api_version)?
            .join("pages")?;

        let mut next_url = Some(initial_url);
        let mut visited = HashSet::new();
        let mut invoices = Vec::new();

        while let Some(url) = next_url {
            executor.cancellation().bail_if_cancelled()?;
            validate_arm_collection_url(&url, &collection_path, "Billing invoices")?;
            ensure!(
                visited.insert(url.clone()),
                "Billing invoices pagination repeated a previously requested URL"
            );
            let page_key =
                page_cache.join(blake3::hash(url.as_str().as_bytes()).to_hex().as_str())?;
            let page = RestRequest::from_method_and_url(Method::GET, url)?
                .authentication(self.authentication.into())
                .cache(page_key)
                .receive_cached::<AzureBillingInvoiceListResponse>(
                    executor,
                    CacheOperationOwner::of::<Self>(),
                )
                .await?;
            executor.cancellation().bail_if_cancelled()?;
            invoices.extend(page.value.iter().cloned());
            next_url = page
                .next_link
                .as_deref()
                .map(str::trim)
                .filter(|link| !link.is_empty())
                .map(|link| Url::parse(link).wrap_err("parsing Billing invoices nextLink URL"))
                .transpose()?;
        }

        Ok(invoices)
    }

    fn build_billing_account_url(&self, account: &str) -> Result<Url> {
        let mut url = Url::parse("https://management.azure.com")
            .wrap_err("constructing Billing account invoices endpoint")?;
        url.path_segments_mut()
            .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
            .extend([
                "providers",
                "Microsoft.Billing",
                "billingAccounts",
                account.trim(),
                "invoices",
            ]);
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("api-version", BILLING_INVOICES_API_VERSION);
        if let Some(start) = self.period_start_date {
            pairs.append_pair("periodStartDate", &start.to_string());
        }
        if let Some(end) = self.period_end_date {
            pairs.append_pair("periodEndDate", &end.to_string());
        }
        drop(pairs);
        Ok(url)
    }

    fn build_subscription_url(&self, subscription_id: &str) -> Result<Url> {
        let mut url = Url::parse("https://management.azure.com")
            .wrap_err("constructing Billing subscription invoices endpoint")?;
        url.path_segments_mut()
            .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
            .extend([
                "providers",
                "Microsoft.Billing",
                "billingAccounts",
                "default",
                "billingSubscriptions",
                subscription_id,
                "invoices",
            ]);
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("api-version", BILLING_INVOICES_API_VERSION);
        if let Some(start) = self.period_start_date {
            pairs.append_pair("periodStartDate", &format_mm_dd_yyyy(start));
        }
        if let Some(end) = self.period_end_date {
            pairs.append_pair("periodEndDate", &format_mm_dd_yyyy(end));
        }
        drop(pairs);
        Ok(url)
    }

    fn build_legacy_subscription_url(&self, subscription_id: &str) -> Result<Url> {
        let mut url = Url::parse("https://management.azure.com")
            .wrap_err("constructing legacy Billing subscription invoices endpoint")?;
        url.path_segments_mut()
            .map_err(|_| eyre!("ARM endpoint cannot contain path segments"))?
            .extend([
                "subscriptions",
                subscription_id,
                "providers",
                "Microsoft.Billing",
                "invoices",
            ]);
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair(
            "api-version",
            BILLING_INVOICES_LEGACY_SUBSCRIPTION_API_VERSION,
        );
        if let Some(start) = self.period_start_date {
            pairs.append_pair("periodStartDate", &start.to_string());
        }
        if let Some(end) = self.period_end_date {
            pairs.append_pair("periodEndDate", &end.to_string());
        }
        drop(pairs);
        Ok(url)
    }
}

fn format_mm_dd_yyyy(date: Date) -> String {
    format!("{:02}-{:02}-{:04}", date.month(), date.day(), date.year())
}

impl Operation for AzureBillingInvoiceListRequest {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureBillingInvoice>;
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
            self.validate_inputs()?;
            let executor = executor.with_authentication_lease(&self.authentication.into())?;

            match &self.scope {
                AzureBillingInvoiceScope::BillingAccount(account) => {
                    let url = self.build_billing_account_url(account)?;
                    self.fetch_pages(url, BILLING_INVOICES_API_VERSION, &executor)
                        .await
                }
                AzureBillingInvoiceScope::Subscription(subscription_id) => {
                    let sub = subscription_id.to_string();
                    let primary_url = self.build_subscription_url(&sub)?;
                    match self
                        .fetch_pages(primary_url, BILLING_INVOICES_API_VERSION, &executor)
                        .await
                    {
                        Ok(invoices) => Ok(invoices),
                        Err(primary_error)
                            if primary_error.downcast_ref::<RestHttpError>().is_some_and(
                                |http_error| {
                                    matches!(
                                        http_error.status,
                                        StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND
                                    )
                                },
                            ) =>
                        {
                            let fallback_url = self.build_legacy_subscription_url(&sub)?;
                            self.fetch_pages(
                                fallback_url,
                                BILLING_INVOICES_LEGACY_SUBSCRIPTION_API_VERSION,
                                &executor,
                            )
                            .await
                            .wrap_err_with(|| {
                                format!(
                                    "legacy subscription invoice fallback failed after primary 2024-04-01 error: {primary_error:#}"
                                )
                            })
                        }
                        Err(error) => Err(error),
                    }
                }
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBillingInvoiceListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingInvoiceListRequest);
cloud_terrastodon_registry::register_operation!(AzureBillingInvoiceListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureBillingInvoiceListRequest,
    name = "billing-invoice-list",
    cached
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_azure_types::SubscriptionId;
    use cloud_terrastodon_azure_types::uuid::Uuid;

    #[test]
    fn validates_billing_account_segments_and_period_ordering() {
        let authentication = test_authentication();
        let bad_account = AzureBillingInvoiceListRequest {
            authentication,
            scope: AzureBillingInvoiceScope::BillingAccount("../other".to_owned()),
            period_start_date: None,
            period_end_date: None,
        };
        assert!(bad_account.validate_inputs().is_err());

        let inverted_dates = AzureBillingInvoiceListRequest {
            authentication,
            scope: AzureBillingInvoiceScope::Subscription(SubscriptionId::new(Uuid::nil())),
            period_start_date: Some(Date::constant(2026, 6, 1)),
            period_end_date: Some(Date::constant(2026, 5, 1)),
        };
        assert!(inverted_dates.validate_inputs().is_err());
    }

    #[test]
    fn builds_expected_billing_account_and_subscription_urls() -> Result<()> {
        let authentication = test_authentication();
        let start = Date::constant(2026, 1, 5);
        let end = Date::constant(2026, 6, 30);

        let account_req = AzureBillingInvoiceListRequest {
            authentication,
            scope: AzureBillingInvoiceScope::BillingAccount("acct-123".to_owned()),
            period_start_date: Some(start),
            period_end_date: Some(end),
        };
        let account_url = account_req.build_billing_account_url("acct-123")?;
        assert_eq!(
            account_url.as_str(),
            "https://management.azure.com/providers/Microsoft.Billing/billingAccounts/acct-123/invoices?api-version=2024-04-01&periodStartDate=2026-01-05&periodEndDate=2026-06-30"
        );

        let sub = SubscriptionId::new(Uuid::nil()).to_string();
        let sub_url = account_req.build_subscription_url(&sub)?;
        assert_eq!(
            sub_url.as_str(),
            "https://management.azure.com/providers/Microsoft.Billing/billingAccounts/default/billingSubscriptions/00000000-0000-0000-0000-000000000000/invoices?api-version=2024-04-01&periodStartDate=01-05-2026&periodEndDate=06-30-2026"
        );
        Ok(())
    }
}
