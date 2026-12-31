use crate::cost_management_row_parsing::arbitrary_currency;
use crate::cost_management_row_parsing::arbitrary_finite_amount;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use std::fmt;

/// A currency-qualified monetary amount returned on Azure Billing resources.
///
/// Official reference:
/// [Invoices - List By Billing Account (2024-04-01) `Amount`](https://learn.microsoft.com/en-us/rest/api/billing/invoices/list-by-billing-account?view=rest-billing-2024-04-01#amount).
#[derive(Debug, Clone, Default, PartialEq, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBillingAmount {
    #[facet(default)]
    pub currency: Option<String>,
    #[facet(default)]
    pub value: Option<f64>,
}

impl fmt::Display for AzureBillingAmount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.currency.as_deref(), self.value) {
            (Some(currency), Some(value)) => write!(f, "{value:.2} {currency}"),
            (None, Some(value)) => write!(f, "{value:.2}"),
            (Some(currency), None) => f.write_str(currency),
            (None, None) => f.write_str("—"),
        }
    }
}

impl<'a> Arbitrary<'a> for AzureBillingAmount {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            currency: Some(arbitrary_currency(u)?),
            value: Some(arbitrary_finite_amount(u)?),
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBillingAmount);
cloud_terrastodon_registry::register_arbitrary!(AzureBillingAmount);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_billing_amount_variants_cleanly() {
        assert_eq!(
            AzureBillingAmount {
                currency: Some("USD".to_owned()),
                value: Some(123.4),
            }
            .to_string(),
            "123.40 USD"
        );
        assert_eq!(
            AzureBillingAmount {
                currency: None,
                value: Some(5.0),
            }
            .to_string(),
            "5.00"
        );
        assert_eq!(AzureBillingAmount::default().to_string(), "—");
    }
}
