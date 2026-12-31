use crate::AzureBillingAccount;
use crate::VecDefaultNullProxy;
use arbitrary::Arbitrary;
use facet::Facet;

/// One page returned by Azure Billing `Billing Accounts - List`.
///
/// Official reference:
/// [Billing Accounts - List (2024-04-01) `BillingAccountListResult`](https://learn.microsoft.com/en-us/rest/api/billing/billing-accounts/list?view=rest-billing-2024-04-01#billingaccountlistresult).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingAccountListResponse {
    #[facet(default, proxy = VecDefaultNullProxy<AzureBillingAccount>)]
    pub value: Vec<AzureBillingAccount>,
    #[facet(default)]
    pub next_link: Option<String>,
    #[facet(default)]
    pub total_count: Option<i64>,
}

cloud_terrastodon_registry::register_thing!(AzureBillingAccountListResponse);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingAccountListResponse);
