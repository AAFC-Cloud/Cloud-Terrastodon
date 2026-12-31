use crate::cost_management_row_parsing::arbitrary_currency;
use crate::cost_management_row_parsing::arbitrary_finite_amount;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;

/// Current or forecasted spend tracked against an Azure Consumption budget.
///
/// Official references:
/// - [Budgets - List (2023-05-01) `CurrentSpend`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#currentspend)
/// - [Budgets - List (2023-05-01) `ForecastSpend`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#forecastspend)
#[derive(Debug, Clone, PartialEq, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBudgetSpend {
    pub amount: f64,
    pub unit: String,
}

impl<'a> Arbitrary<'a> for AzureBudgetSpend {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            amount: arbitrary_finite_amount(u)?,
            unit: arbitrary_currency(u)?,
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBudgetSpend);
cloud_terrastodon_registry::register_arbitrary!(AzureBudgetSpend);
