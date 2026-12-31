use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use crate::scope_cost::cost_series_summary::CostSeriesSummary;
use crate::scope_cost::cost_stacked_day::CostStackedDay;
use cloud_terrastodon_azure::AzureCostRow;
use std::collections::BTreeMap;
use std::collections::HashMap;

/// Default maximum number of distinct named series before remaining items roll into `Others`.
pub(crate) const DEFAULT_MAX_STACKED_SERIES: usize = 8;

/// Aggregated multi-series time-series data for stacked column charts and legends.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CostStackedSeries {
    pub currency: String,
    pub series: Vec<CostSeriesSummary>,
    pub days: Vec<CostStackedDay>,
    pub grand_total: f64,
}

impl CostStackedSeries {
    /// Aggregate raw [`AzureCostRow`] entries into a deterministic top-N + `Others`
    /// stacked series matching the selected grouping dimension and granularity.
    #[must_use]
    pub fn from_rows(
        rows: &[AzureCostRow],
        group_by: CostGroupByOption,
        granularity: CostGranularityOption,
        max_named_series: usize,
    ) -> Self {
        let currency = rows
            .iter()
            .find_map(|row| {
                let trimmed = row.currency.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
            .unwrap_or_default();

        if rows.is_empty() {
            return Self {
                currency,
                series: Vec::new(),
                days: Vec::new(),
                grand_total: 0.0,
            };
        }

        let mut series_totals: HashMap<String, f64> = HashMap::new();
        let mut by_date: BTreeMap<String, HashMap<String, f64>> = BTreeMap::new();
        let mut grand_total = 0.0;

        for row in rows {
            if !row.cost.is_finite() {
                continue;
            }
            grand_total += row.cost;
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
            let label = group_by.row_label(row);
            *series_totals.entry(label.clone()).or_insert(0.0) += row.cost;
            *by_date
                .entry(date_key)
                .or_default()
                .entry(label)
                .or_insert(0.0) += row.cost;
        }

        let mut ranked: Vec<(String, f64)> = series_totals.into_iter().collect();
        ranked.sort_by(|(label_a, cost_a), (label_b, cost_b)| {
            cost_b.total_cmp(cost_a).then_with(|| label_a.cmp(label_b))
        });

        let cap = max_named_series.max(1);
        let has_others = ranked.len() > cap;
        let named_count = if has_others { cap } else { ranked.len() };

        let mut series = Vec::with_capacity(named_count + usize::from(has_others));
        let mut label_to_index: HashMap<String, usize> = HashMap::new();

        for (index, (label, total_cost)) in ranked.iter().take(named_count).enumerate() {
            series.push(CostSeriesSummary {
                label: label.clone(),
                total_cost: *total_cost,
                is_others: false,
            });
            label_to_index.insert(label.clone(), index);
        }

        if has_others {
            let others_total: f64 = ranked.iter().skip(named_count).map(|(_, cost)| *cost).sum();
            let others_index = series.len();
            series.push(CostSeriesSummary {
                label: "Others".to_owned(),
                total_cost: others_total,
                is_others: true,
            });
            for (label, _) in ranked.iter().skip(named_count) {
                label_to_index.insert(label.clone(), others_index);
            }
        }

        let series_count = series.len();
        let mut running = vec![0.0_f64; series_count];
        let mut days = Vec::with_capacity(by_date.len());

        for (date, bucket) in by_date {
            let mut segments = vec![0.0_f64; series_count];
            for (label, cost) in bucket {
                if let Some(&index) = label_to_index.get(&label) {
                    segments[index] += cost;
                }
            }
            if granularity == CostGranularityOption::Accumulated {
                for (index, value) in segments.iter_mut().enumerate() {
                    running[index] += *value;
                    *value = running[index];
                }
            }
            let total_cost = segments.iter().sum();
            days.push(CostStackedDay {
                date,
                total_cost,
                segments,
            });
        }

        Self {
            currency,
            series,
            days,
            grand_total,
        }
    }
}
