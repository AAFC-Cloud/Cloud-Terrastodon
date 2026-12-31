use crate::scope_cost::cost_amount_display::CostAmountDisplay;
use crate::scope_cost::cost_formatting::build_resource_group_id;
use crate::scope_cost::cost_formatting::parse_arm_resource_metadata;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::SubscriptionId;
use facet::Facet;
use std::collections::HashMap;

/// Flat table row for non-Resource groupings in the Cost Analysis Table view.
#[derive(Clone, Debug, PartialEq, Facet)]
pub(crate) struct CostAnalysisDimensionRow {
    pub row_key: String,
    pub date: String,
    pub dimension: String,
    pub resource_group_target: Option<AzureResourceGroupId>,
    pub secondary: String,
    pub cost: CostAmountDisplay,
    pub share: String,
}

impl CostAnalysisDimensionRow {
    #[must_use]
    pub fn from_cost_rows(
        rows: &[AzureCostRow],
        group_by: CostGroupByOption,
        granularity: CostGranularityOption,
        fallback_subscription: Option<SubscriptionId>,
    ) -> Vec<Self> {
        let total: f64 = rows
            .iter()
            .filter(|row| row.cost.is_finite())
            .map(|row| row.cost)
            .sum();
        let currency = rows
            .iter()
            .find_map(|row| {
                let trimmed = row.currency.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
            .unwrap_or_default();

        type DimensionAccumulatorMap =
            HashMap<(String, String), (String, String, f64, Option<SubscriptionId>)>;
        let mut grouped: DimensionAccumulatorMap = HashMap::new();

        for row in rows {
            if !row.cost.is_finite() {
                continue;
            }
            let date = match granularity {
                CostGranularityOption::None => "Total".to_owned(),
                CostGranularityOption::Accumulated | CostGranularityOption::Daily => row
                    .usage_date
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or("Total")
                    .to_owned(),
            };
            let dimension = group_by.row_label(row);
            let secondary = secondary_label(row, group_by);
            let sub = row
                .subscription_id
                .as_deref()
                .and_then(|value| value.parse::<SubscriptionId>().ok())
                .or_else(|| {
                    row.resource_id
                        .as_deref()
                        .and_then(|id| parse_arm_resource_metadata(id).3)
                })
                .or(fallback_subscription);

            let key = (date.clone(), dimension.to_ascii_lowercase());
            let entry = grouped
                .entry(key)
                .or_insert_with(|| (dimension, secondary.clone(), 0.0, sub));
            entry.2 += row.cost;
            if entry.1 == "—" && secondary != "—" {
                entry.1 = secondary;
            } else if entry.1 != secondary && secondary != "—" && entry.1 != "Multiple" {
                entry.1 = "Multiple".to_owned();
            }
            if entry.3.is_none() {
                entry.3 = sub;
            }
        }

        let denom = if total.abs() > f64::EPSILON {
            total.abs()
        } else {
            1.0
        };

        let mut out: Vec<Self> = grouped
            .into_iter()
            .map(|((date, key_dim), (dimension, secondary, amount, sub))| {
                let resource_group_target =
                    if group_by == CostGroupByOption::ResourceGroup && dimension != "Unassigned" {
                        build_resource_group_id(sub, Some(&dimension))
                    } else {
                        None
                    };
                let pct = (amount / denom) * 100.0;
                Self {
                    row_key: format!("{date}::{key_dim}"),
                    date,
                    dimension,
                    resource_group_target,
                    secondary,
                    cost: CostAmountDisplay::new(amount, currency.clone()),
                    share: format!("{pct:.1}%"),
                }
            })
            .collect();

        out.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| b.cost.amount.total_cmp(&a.cost.amount))
                .then_with(|| a.dimension.cmp(&b.dimension))
        });

        out
    }
}

fn secondary_label(row: &AzureCostRow, group_by: CostGroupByOption) -> String {
    match group_by {
        CostGroupByOption::ServiceName => row.resource_group.clone(),
        CostGroupByOption::ResourceGroup => row.service_name.clone(),
        CostGroupByOption::Location | CostGroupByOption::Meter | CostGroupByOption::ServiceTier => {
            row.service_name.clone()
        }
        CostGroupByOption::ResourceType => row.resource_group.clone(),
        CostGroupByOption::None | CostGroupByOption::Resource => row
            .service_name
            .clone()
            .or_else(|| row.resource_group.clone()),
    }
    .filter(|value| !value.trim().is_empty())
    .unwrap_or_else(|| "—".to_owned())
}
