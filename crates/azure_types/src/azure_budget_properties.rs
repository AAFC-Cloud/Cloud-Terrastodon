use crate::ArbitraryJson;
use crate::AzureBudgetNotification;
use crate::AzureBudgetSpend;
use crate::AzureBudgetTimePeriod;
use crate::HashMapDefaultNullProxy;
use crate::cost_management_row_parsing::arbitrary_finite_amount;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use facet::Facet;
use std::collections::HashMap;

/// Configuration and live spend tracking properties of an Azure Consumption budget.
///
/// Official reference:
/// [Budgets - List (2023-05-01) `BudgetProperties`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#budgetproperties).
#[derive(Debug, Clone, PartialEq, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBudgetProperties {
    pub category: String,
    pub amount: f64,
    pub time_grain: String,
    pub time_period: AzureBudgetTimePeriod,
    #[facet(default)]
    pub filter: Option<ArbitraryJson>,
    #[facet(default)]
    pub current_spend: Option<AzureBudgetSpend>,
    #[facet(default)]
    pub forecast_spend: Option<AzureBudgetSpend>,
    #[facet(default, proxy = HashMapDefaultNullProxy<AzureBudgetNotification>)]
    pub notifications: HashMap<String, AzureBudgetNotification>,
}

impl<'a> Arbitrary<'a> for AzureBudgetProperties {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        const CATEGORIES: &[&str] = &["Cost", "Usage"];
        const TIME_GRAINS: &[&str] = &["Monthly", "Quarterly", "Annually", "BillingMonth"];
        let amount = arbitrary_finite_amount(u)?.max(10.0);
        let mut notifications = HashMap::new();
        if u.arbitrary()? {
            notifications.insert("Actual_GreaterThan_80_Percent".to_owned(), u.arbitrary()?);
        }
        Ok(Self {
            category: (*u.choose(CATEGORIES)?).to_owned(),
            amount,
            time_grain: (*u.choose(TIME_GRAINS)?).to_owned(),
            time_period: u.arbitrary()?,
            filter: None,
            current_spend: u.arbitrary()?,
            forecast_spend: u.arbitrary()?,
            notifications,
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureBudgetProperties);
cloud_terrastodon_registry::register_arbitrary!(AzureBudgetProperties);
