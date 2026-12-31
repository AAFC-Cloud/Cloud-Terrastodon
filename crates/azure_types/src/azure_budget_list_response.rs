use crate::AzureBudget;
use crate::VecDefaultNullProxy;
use arbitrary::Arbitrary;
use facet::Facet;

/// One page returned by Azure Consumption `Budgets - List`.
///
/// Official reference:
/// [Budgets - List (2023-05-01) `BudgetsListResult`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#budgetslistresult).
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBudgetListResponse {
    #[facet(default, proxy = VecDefaultNullProxy<AzureBudget>)]
    pub value: Vec<AzureBudget>,
    #[facet(default)]
    pub next_link: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureBudgetListResponse);
cloud_terrastodon_registry::register_arbitrary!(AzureBudgetListResponse);
