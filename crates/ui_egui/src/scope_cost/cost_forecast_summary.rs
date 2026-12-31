use crate::scope_cost::cost_daily_point::CostDailyPoint;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use cloud_terrastodon_azure::AzureCostForecastRow;
use cloud_terrastodon_azure::AzureCostRow;
use std::collections::BTreeMap;

/// Combined actual and forecast time-series summary for the Cost Analysis KPI strip and area chart.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CostForecastSummary {
    pub currency: String,
    pub actual_total: f64,
    pub total_forecast: Option<f64>,
    pub actual_points: Vec<CostDailyPoint>,
    pub forecast_points: Vec<CostDailyPoint>,
}

impl CostForecastSummary {
    /// Combine loaded actual cost rows and optional forecast rows into daily and
    /// cumulative curves plus period-end totals.
    #[must_use]
    pub fn from_rows(
        actual_rows: &[AzureCostRow],
        forecast_rows: Option<&[AzureCostForecastRow]>,
        granularity: CostGranularityOption,
    ) -> Self {
        let currency = actual_rows
            .iter()
            .find_map(|row| non_empty(&row.currency))
            .or_else(|| {
                forecast_rows.and_then(|rows| rows.iter().find_map(|row| non_empty(&row.currency)))
            })
            .unwrap_or_default();

        let mut actual_by_date: BTreeMap<String, f64> = BTreeMap::new();
        let mut actual_total = 0.0;
        for row in actual_rows {
            if !row.cost.is_finite() {
                continue;
            }
            actual_total += row.cost;
            let date_key = match granularity {
                CostGranularityOption::None => "Total".to_owned(),
                CostGranularityOption::Accumulated | CostGranularityOption::Daily => row
                    .usage_date
                    .as_deref()
                    .map(str::trim)
                    .filter(|date| !date.is_empty())
                    .unwrap_or("Total")
                    .to_owned(),
            };
            *actual_by_date.entry(date_key).or_insert(0.0) += row.cost;
        }

        let mut cumulative = 0.0;
        let mut actual_points = Vec::with_capacity(actual_by_date.len());
        for (date, daily_cost) in &actual_by_date {
            cumulative += *daily_cost;
            actual_points.push(CostDailyPoint {
                date: date.clone(),
                daily_cost: *daily_cost,
                cumulative_cost: cumulative,
                is_forecast: false,
                confidence_lower: None,
                confidence_upper: None,
            });
        }

        let Some(forecast_rows) = forecast_rows.filter(|rows| !rows.is_empty()) else {
            return Self {
                currency,
                actual_total,
                total_forecast: None,
                actual_points,
                forecast_points: Vec::new(),
            };
        };

        let last_actual_date = actual_points
            .last()
            .filter(|point| point.date != "Total")
            .map(|point| point.date.as_str());

        let has_actual_status = forecast_rows.iter().any(|row| {
            row.cost_status
                .as_deref()
                .is_some_and(|status| status.eq_ignore_ascii_case("Actual"))
        });

        let mut forecast_by_date: BTreeMap<String, (f64, Option<f64>, Option<f64>)> =
            BTreeMap::new();
        let mut future_forecast_sum = 0.0;
        let mut all_forecast_rows_sum = 0.0;

        for row in forecast_rows {
            if !row.cost.is_finite() {
                continue;
            }
            all_forecast_rows_sum += row.cost;
            let is_actual_row = row
                .cost_status
                .as_deref()
                .is_some_and(|status| status.eq_ignore_ascii_case("Actual"));
            if is_actual_row {
                continue;
            }
            let date = row
                .usage_date
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            if let (Some(last_actual), Some(row_date)) = (last_actual_date, date)
                && row_date <= last_actual
            {
                continue;
            }
            future_forecast_sum += row.cost;
            if granularity != CostGranularityOption::None
                && let Some(row_date) = date
            {
                let entry = forecast_by_date
                    .entry(row_date.to_owned())
                    .or_insert((0.0, None, None));
                entry.0 += row.cost;
                if let Some(lower) = row.confidence_lower.filter(|value| value.is_finite()) {
                    entry.1 = Some(entry.1.unwrap_or(0.0) + lower);
                }
                if let Some(upper) = row.confidence_upper.filter(|value| value.is_finite()) {
                    entry.2 = Some(entry.2.unwrap_or(0.0) + upper);
                }
            }
        }

        let total_forecast = if has_actual_status || actual_rows.is_empty() {
            Some(all_forecast_rows_sum)
        } else {
            Some(actual_total + future_forecast_sum)
        };

        let mut forecast_cumulative = cumulative;
        let mut lower_cumulative = cumulative;
        let mut upper_cumulative = cumulative;
        let mut forecast_points = Vec::with_capacity(forecast_by_date.len());
        for (date, (daily_cost, lower, upper)) in forecast_by_date {
            forecast_cumulative += daily_cost;
            let point_lower = lower.map(|value| {
                lower_cumulative += value;
                if granularity == CostGranularityOption::Accumulated {
                    lower_cumulative
                } else {
                    value
                }
            });
            let point_upper = upper.map(|value| {
                upper_cumulative += value;
                if granularity == CostGranularityOption::Accumulated {
                    upper_cumulative
                } else {
                    value
                }
            });
            forecast_points.push(CostDailyPoint {
                date,
                daily_cost,
                cumulative_cost: forecast_cumulative,
                is_forecast: true,
                confidence_lower: point_lower,
                confidence_upper: point_upper,
            });
        }

        Self {
            currency,
            actual_total,
            total_forecast,
            actual_points,
            forecast_points,
        }
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
