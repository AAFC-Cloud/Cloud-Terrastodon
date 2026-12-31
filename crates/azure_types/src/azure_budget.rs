use crate::AzureBudgetProperties;
use arbitrary::Arbitrary;
use facet::Facet;

/// An Azure Consumption budget resource.
///
/// Official reference:
/// [Budgets - List (2023-05-01) `Budget`](https://learn.microsoft.com/en-us/rest/api/consumption/budgets/list?view=rest-consumption-2023-05-01#budget).
#[derive(Debug, Clone, PartialEq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureBudget {
    pub id: String,
    pub name: String,
    #[facet(rename = "type")]
    pub kind: String,
    #[facet(rename = "eTag", default)]
    pub e_tag: Option<String>,
    pub properties: AzureBudgetProperties,
}

impl AzureBudget {
    /// Percentage of the configured budget amount already spent (`0.0`..=unbounded),
    /// or `None` when `current_spend` is absent or the budget amount is non-positive.
    #[must_use]
    pub fn percent_used(&self) -> Option<f64> {
        if self.properties.amount <= 0.0 || !self.properties.amount.is_finite() {
            return None;
        }
        let current = self.properties.current_spend.as_ref()?;
        Some((current.amount / self.properties.amount) * 100.0)
    }

    /// Percentage of the configured budget amount forecasted for the period,
    /// or `None` when `forecast_spend` is absent or the budget amount is non-positive.
    #[must_use]
    pub fn percent_forecasted(&self) -> Option<f64> {
        if self.properties.amount <= 0.0 || !self.properties.amount.is_finite() {
            return None;
        }
        let forecast = self.properties.forecast_spend.as_ref()?;
        Some((forecast.amount / self.properties.amount) * 100.0)
    }

    /// Currency or spend unit reported by `current_spend`, falling back to `forecast_spend`.
    #[must_use]
    pub fn currency(&self) -> Option<&str> {
        self.properties
            .current_spend
            .as_ref()
            .or(self.properties.forecast_spend.as_ref())
            .map(|spend| spend.unit.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(AzureBudget);
cloud_terrastodon_registry::register_arbitrary!(AzureBudget);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AzureBudgetSpend;
    use crate::AzureBudgetTimePeriod;
    use jiff::Timestamp;
    use std::collections::HashMap;

    fn sample_budget(amount: f64, current: Option<f64>, forecast: Option<f64>) -> AzureBudget {
        AzureBudget {
            id: "/subscriptions/00000000-0000-0000-0000-000000000000/providers/Microsoft.Consumption/budgets/monthly-cap".to_owned(),
            name: "monthly-cap".to_owned(),
            kind: "Microsoft.Consumption/budgets".to_owned(),
            e_tag: None,
            properties: AzureBudgetProperties {
                category: "Cost".to_owned(),
                amount,
                time_grain: "Monthly".to_owned(),
                time_period: AzureBudgetTimePeriod {
                    start_date: Timestamp::UNIX_EPOCH,
                    end_date: None,
                },
                filter: None,
                current_spend: current.map(|value| AzureBudgetSpend {
                    amount: value,
                    unit: "USD".to_owned(),
                }),
                forecast_spend: forecast.map(|value| AzureBudgetSpend {
                    amount: value,
                    unit: "EUR".to_owned(),
                }),
                notifications: HashMap::new(),
            },
        }
    }

    #[test]
    fn computes_percent_used_forecasted_and_currency_fallback() {
        let budget = sample_budget(200.0, Some(50.0), Some(250.0));
        assert_eq!(budget.percent_used(), Some(25.0));
        assert_eq!(budget.percent_forecasted(), Some(125.0));
        assert_eq!(budget.currency(), Some("USD"));

        let forecast_only = sample_budget(100.0, None, Some(80.0));
        assert_eq!(forecast_only.percent_used(), None);
        assert_eq!(forecast_only.percent_forecasted(), Some(80.0));
        assert_eq!(forecast_only.currency(), Some("EUR"));

        let zero_budget = sample_budget(0.0, Some(10.0), Some(20.0));
        assert_eq!(zero_budget.percent_used(), None);
        assert_eq!(zero_budget.percent_forecasted(), None);
    }
}
