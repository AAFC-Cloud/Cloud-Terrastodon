use crate::AzureBillingInvoice;
use crate::VecDefaultNullProxy;
use arbitrary::Arbitrary;
use facet::Facet;

/// One page returned by Azure Billing `Invoices - List`.
///
/// Official reference:
/// [Invoices - List By Billing Account (2024-04-01) `InvoiceListResult`](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-account?view=rest-billing-2024-04-01#invoicelistresult).
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingInvoiceListResponse {
    #[facet(default, proxy = VecDefaultNullProxy<AzureBillingInvoice>)]
    pub value: Vec<AzureBillingInvoice>,
    #[facet(default)]
    pub next_link: Option<String>,
    #[facet(default)]
    pub total_count: Option<i64>,
}

cloud_terrastodon_registry::register_thing!(AzureBillingInvoiceListResponse);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingInvoiceListResponse);
