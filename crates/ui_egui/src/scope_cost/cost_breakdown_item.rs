use crate::scope_cost::cost_breakdown_dimension::CostBreakdownDimension;
use crate::scope_cost::cost_formatting::build_resource_group_id;
use crate::scope_cost::cost_formatting::parse_arm_resource_metadata;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::SubscriptionId;
use std::collections::HashMap;

/// One ranked bar item in a Cost Analysis breakdown card (Service name, Location, or Resource group).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CostBreakdownItem {
    pub label: String,
    pub cost: f64,
    pub share: f64,
    pub resource_group_id: Option<AzureResourceGroupId>,
}

impl CostBreakdownItem {
    /// Aggregate rows for one breakdown dimension, returning items sorted by cost descending.
    ///
    /// Returns `(currency, total, items)`.
    #[must_use]
    pub fn aggregate(
        rows: &[AzureCostRow],
        dimension: CostBreakdownDimension,
        fallback_subscription: Option<SubscriptionId>,
    ) -> (String, f64, Vec<Self>) {
        let currency = rows
            .iter()
            .find_map(|row| {
                let trimmed = row.currency.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
            .unwrap_or_default();

        let mut totals: HashMap<String, (String, f64, Option<SubscriptionId>)> = HashMap::new();
        let mut grand_total = 0.0;

        for row in rows {
            if !row.cost.is_finite() {
                continue;
            }
            grand_total += row.cost;
            let label = dimension
                .extract(row)
                .unwrap_or_else(|| "Unassigned".to_owned());
            let key = label.to_ascii_lowercase();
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
            let entry = totals.entry(key).or_insert((label, 0.0, sub));
            entry.1 += row.cost;
            if entry.2.is_none() {
                entry.2 = sub;
            }
        }

        let positive_denominator = if grand_total.abs() > f64::EPSILON {
            grand_total.abs()
        } else {
            1.0
        };

        let mut items: Vec<Self> = totals
            .into_values()
            .map(|(label, cost, sub)| {
                let resource_group_id = if dimension == CostBreakdownDimension::ResourceGroup
                    && label != "Unassigned"
                {
                    build_resource_group_id(sub, Some(&label))
                } else {
                    None
                };
                Self {
                    label,
                    cost,
                    share: (cost / positive_denominator).clamp(0.0, 1.0),
                    resource_group_id,
                }
            })
            .collect();

        items.sort_by(|a, b| {
            b.cost
                .total_cmp(&a.cost)
                .then_with(|| a.label.cmp(&b.label))
        });

        (currency, grand_total, items)
    }
}
