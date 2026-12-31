use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use jiff::Timestamp;

/// Active start and optional end timestamps for an Azure Consumption budget.
///
/// Official reference:
/// [Budgets - List (2023-05-01) `BudgetTimePeriod`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#budgettimeperiod).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBudgetTimePeriod {
    pub start_date: Timestamp,
    #[facet(default)]
    pub end_date: Option<Timestamp>,
}

impl<'a> Arbitrary<'a> for AzureBudgetTimePeriod {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let [first, second]: [Timestamp; 2] = u.arbitrary()?;
        let start_date = first.min(second);
        let end_date = if u.arbitrary()? {
            Some(first.max(second))
        } else {
            None
        };
        Ok(Self {
            start_date,
            end_date,
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBudgetTimePeriod);
cloud_terrastodon_registry::register_arbitrary!(AzureBudgetTimePeriod);
