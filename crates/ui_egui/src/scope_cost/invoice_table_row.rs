use crate::scope_cost::cost_amount_display::CostAmountDisplay;
use crate::scope_cost::cost_formatting::normalize_display_date;
use cloud_terrastodon_azure::AzureBillingAmount;
use cloud_terrastodon_azure::AzureBillingInvoice;
use facet::Facet;
use std::sync::Arc;

/// Projected row for the Invoices `ReflectedTable`.
#[derive(Clone, Debug, Facet)]
pub(crate) struct InvoiceTableRow {
    pub id: String,
    pub invoice_name: String,
    pub status: String,
    pub invoice_date: String,
    pub due_date: String,
    pub billed_amount: Option<CostAmountDisplay>,
    pub amount_due: Option<CostAmountDisplay>,
    pub period: String,
    pub document_type: String,
    pub invoice: Arc<AzureBillingInvoice>,
}

impl InvoiceTableRow {
    #[must_use]
    pub fn from_invoices(invoices: &[AzureBillingInvoice]) -> Vec<Self> {
        invoices
            .iter()
            .map(|invoice| {
                let props = invoice.properties.as_ref();
                let start = normalize_display_date(
                    props.and_then(|p| p.invoice_period_start_date.as_deref()),
                );
                let end = normalize_display_date(
                    props.and_then(|p| p.invoice_period_end_date.as_deref()),
                );
                let period = match (start.as_str(), end.as_str()) {
                    ("—", "—") => "—".to_owned(),
                    (s, "—") => s.to_owned(),
                    ("—", e) => e.to_owned(),
                    (s, e) => format!("{s} – {e}"),
                };
                Self {
                    id: invoice.id.clone(),
                    invoice_name: invoice.name.clone(),
                    status: non_empty_or_dash(props.and_then(|p| p.status.as_deref())),
                    invoice_date: normalize_display_date(
                        props.and_then(|p| p.invoice_date.as_deref()),
                    ),
                    due_date: normalize_display_date(props.and_then(|p| p.due_date.as_deref())),
                    billed_amount: props
                        .and_then(|p| p.billed_amount.as_ref().or(p.total_amount.as_ref()))
                        .and_then(to_cost_amount),
                    amount_due: props
                        .and_then(|p| p.amount_due.as_ref())
                        .and_then(to_cost_amount),
                    period,
                    document_type: non_empty_or_dash(
                        props.and_then(|p| p.document_type.as_deref()),
                    ),
                    invoice: Arc::new(invoice.clone()),
                }
            })
            .collect()
    }
}

fn to_cost_amount(amount: &AzureBillingAmount) -> Option<CostAmountDisplay> {
    let value = amount.value?;
    Some(CostAmountDisplay::new(
        value,
        amount.currency.clone().unwrap_or_default(),
    ))
}

fn non_empty_or_dash(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map_or_else(|| "—".to_owned(), str::to_owned)
}
