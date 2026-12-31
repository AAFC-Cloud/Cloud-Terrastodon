use crate::AzureBillingAccountProperties;
use crate::AzureResourceSystemData;
use crate::StringMapDefaultNullProxy;
use arbitrary::Arbitrary;
use facet::Facet;
use std::collections::HashMap;

/// An Azure Billing account resource.
///
/// Official reference:
/// [Billing Accounts - List (2024-04-01) `BillingAccount`](https://learn.microsoft.com/en-us/rest/api/billing/billing-accounts/list?view=rest-billing-2024-04-01#billingaccount).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingAccount {
    pub id: String,
    pub name: String,
    #[facet(rename = "type")]
    pub kind: String,
    #[facet(default)]
    pub system_data: Option<AzureResourceSystemData>,
    #[facet(default, proxy = StringMapDefaultNullProxy)]
    pub tags: HashMap<String, String>,
    #[facet(default)]
    pub properties: Option<AzureBillingAccountProperties>,
}

cloud_terrastodon_registry::register_thing!(AzureBillingAccount);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingAccount);
