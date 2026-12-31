use crate::scope_cost::budget_progress_display::BudgetProgressDisplay;
use crate::scope_cost::cost_amount_display::CostAmountDisplay;
use cloud_terrastodon_azure::AzureBudget;
use facet::Facet;
use std::sync::Arc;

/// Projected row for the Budgets `ReflectedTable`.
#[derive(Clone, Debug, Facet)]
pub(crate) struct BudgetTableRow {
    pub id: String,
    pub name: String,
    pub time_grain: String,
    pub budget_amount: CostAmountDisplay,
    pub current_spend: Option<CostAmountDisplay>,
    pub forecast_spend: Option<CostAmountDisplay>,
    pub percent_used: BudgetProgressDisplay,
    pub period_start: String,
    pub period_end: String,
    pub notifications: usize,
    pub category: String,
    pub budget: Arc<AzureBudget>,
}

impl BudgetTableRow {
    #[must_use]
    pub fn from_budgets(budgets: &[AzureBudget]) -> Vec<Self> {
        budgets
            .iter()
            .map(|budget| {
                let currency = budget.currency().unwrap_or_default().to_owned();
                let current_spend = budget
                    .properties
                    .current_spend
                    .as_ref()
                    .map(|spend| CostAmountDisplay::new(spend.amount, spend.unit.clone()));
                let forecast_spend = budget
                    .properties
                    .forecast_spend
                    .as_ref()
                    .map(|spend| CostAmountDisplay::new(spend.amount, spend.unit.clone()));
                let period_start = budget
                    .properties
                    .time_period
                    .start_date
                    .strftime("%Y-%m-%d")
                    .to_string();
                let period_end = budget.properties.time_period.end_date.map_or_else(
                    || "—".to_owned(),
                    |end| end.strftime("%Y-%m-%d").to_string(),
                );
                Self {
                    id: budget.id.clone(),
                    name: budget.name.clone(),
                    time_grain: budget.properties.time_grain.clone(),
                    budget_amount: CostAmountDisplay::new(budget.properties.amount, currency),
                    current_spend,
                    forecast_spend,
                    percent_used: BudgetProgressDisplay {
                        percent_used: budget.percent_used(),
                        percent_forecasted: budget.percent_forecasted(),
                    },
                    period_start,
                    period_end,
                    notifications: budget.properties.notifications.len(),
                    category: budget.properties.category.clone(),
                    budget: Arc::new(budget.clone()),
                }
            })
            .collect()
    }
}
