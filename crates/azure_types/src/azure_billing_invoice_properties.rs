use crate::ArbitraryJson;
use crate::AzureBillingAmount;
use arbitrary::Arbitrary;
use facet::Facet;

/// Properties of an Azure Billing invoice.
///
/// Official reference:
/// [Invoices - List By Billing Account (2024-04-01) `InvoiceProperties`](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-account?view=rest-billing-2024-04-01#invoiceproperties).
#[derive(Debug, Clone, Default, PartialEq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingInvoiceProperties {
    #[facet(default)]
    pub amount_due: Option<AzureBillingAmount>,
    #[facet(default)]
    pub azure_prepayment_applied: Option<AzureBillingAmount>,
    #[facet(default)]
    pub billed_amount: Option<AzureBillingAmount>,
    #[facet(default)]
    pub billed_document_id: Option<String>,
    #[facet(default)]
    pub billing_profile_display_name: Option<String>,
    #[facet(default)]
    pub billing_profile_id: Option<String>,
    #[facet(default)]
    pub credit_amount: Option<AzureBillingAmount>,
    #[facet(default)]
    pub credit_for_document_id: Option<String>,
    #[facet(default)]
    pub document_type: Option<String>,
    #[facet(default)]
    pub documents: Option<Vec<ArbitraryJson>>,
    #[facet(default)]
    pub due_date: Option<String>,
    #[facet(default)]
    pub failed_payments: Option<Vec<ArbitraryJson>>,
    #[facet(default)]
    pub free_azure_credit_applied: Option<AzureBillingAmount>,
    #[facet(default)]
    pub invoice_date: Option<String>,
    #[facet(default)]
    pub invoice_period_end_date: Option<String>,
    #[facet(default)]
    pub invoice_period_start_date: Option<String>,
    #[facet(default)]
    pub invoice_type: Option<String>,
    #[facet(default)]
    pub is_monthly_invoice: Option<bool>,
    #[facet(default)]
    pub payments: Option<Vec<ArbitraryJson>>,
    #[facet(default)]
    pub purchase_order_number: Option<String>,
    #[facet(default)]
    pub rebill_details: Option<ArbitraryJson>,
    #[facet(default)]
    pub refund_details: Option<ArbitraryJson>,
    #[facet(default)]
    pub special_taxation_type: Option<String>,
    #[facet(default)]
    pub status: Option<String>,
    #[facet(default)]
    pub sub_total: Option<AzureBillingAmount>,
    #[facet(default)]
    pub subscription_id: Option<String>,
    #[facet(default)]
    pub subscription_name: Option<String>,
    #[facet(default)]
    pub tax_amount: Option<AzureBillingAmount>,
    #[facet(default)]
    pub total_amount: Option<AzureBillingAmount>,
}

cloud_terrastodon_registry::register_thing!(AzureBillingInvoiceProperties);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingInvoiceProperties);
