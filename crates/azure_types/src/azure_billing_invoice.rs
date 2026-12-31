use crate::AzureBillingInvoiceProperties;
use crate::AzureResourceSystemData;
use crate::StringMapDefaultNullProxy;
use arbitrary::Arbitrary;
use facet::Facet;
use std::collections::HashMap;

/// An Azure Billing invoice resource.
///
/// Official references:
/// - [Invoices - List By Billing Account (2024-04-01) `Invoice`](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-account?view=rest-billing-2024-04-01#invoice)
/// - [Invoices - List By Billing Subscription (2024-04-01) `Invoice`](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-subscription?view=rest-billing-2024-04-01#invoice)
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingInvoice {
    pub id: String,
    pub name: String,
    #[facet(rename = "type")]
    pub kind: String,
    #[facet(default)]
    pub system_data: Option<AzureResourceSystemData>,
    #[facet(default, proxy = StringMapDefaultNullProxy)]
    pub tags: HashMap<String, String>,
    #[facet(default)]
    pub properties: Option<AzureBillingInvoiceProperties>,
}

cloud_terrastodon_registry::register_thing!(AzureBillingInvoice);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingInvoice);
