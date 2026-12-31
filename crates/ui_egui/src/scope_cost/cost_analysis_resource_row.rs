use crate::portal_tab_target::PortalTabTarget;
use crate::scope_cost::cost_amount_display::CostAmountDisplay;
use crate::scope_cost::cost_analysis_meter_row::CostAnalysisMeterRow;
use crate::scope_cost::cost_formatting::build_resource_group_id;
use crate::scope_cost::cost_formatting::parse_arm_resource_metadata;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::ScopeImpl;
use cloud_terrastodon_azure::SubscriptionId;
use facet::Facet;
use std::collections::HashMap;

/// Outer resource row for the Cost Analysis Table view (`Date | Resource | Resource type | Location | Resource group | Cost`),
/// carrying nested [`CostAnalysisMeterRow`] breakdowns revealed when the row is expanded.
#[derive(Clone, Debug, PartialEq, Facet)]
pub(crate) struct CostAnalysisResourceRow {
    pub row_key: String,
    pub date: String,
    pub resource: String,
    pub resource_id: Option<String>,
    pub resource_target: Option<PortalTabTarget>,
    pub resource_type: String,
    pub location: String,
    pub resource_group: String,
    pub resource_group_target: Option<AzureResourceGroupId>,
    pub cost: CostAmountDisplay,
    pub meter_count: usize,
    pub meters: Vec<CostAnalysisMeterRow>,
}

impl CostAnalysisResourceRow {
    /// Group flat [`AzureCostRow`] values by `(usage_date, resource)` and roll their
    /// `(service_name, service_tier, meter)` line items into nested [`CostAnalysisMeterRow`] children.
    #[must_use]
    pub fn from_cost_rows(
        rows: &[AzureCostRow],
        granularity: CostGranularityOption,
        fallback_subscription: Option<SubscriptionId>,
        resource_locations: &HashMap<String, String>,
    ) -> Vec<Self> {
        type MeterAccumulatorMap = HashMap<(String, String, String), (String, String, String, f64)>;

        struct ResourceAccumulator {
            date: String,
            resource: String,
            resource_id: Option<String>,
            resource_type: Option<String>,
            location: Option<String>,
            resource_group: Option<String>,
            subscription_id: Option<SubscriptionId>,
            currency: String,
            total_cost: f64,
            meters: MeterAccumulatorMap,
        }

        let mut grouped: HashMap<(String, String), ResourceAccumulator> = HashMap::new();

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

            let (parsed_name, parsed_type, parsed_rg, parsed_sub) = row
                .resource_id
                .as_deref()
                .map(parse_arm_resource_metadata)
                .unwrap_or((None, None, None, None));

            let resource_id = non_empty(row.resource_id.as_deref());
            let resource = non_empty(row.resource_name.as_deref())
                .or(parsed_name)
                .unwrap_or_else(|| "Unassigned".to_owned());
            let resource_type = non_empty(row.resource_type.as_deref()).or(parsed_type);
            let resource_group = non_empty(row.resource_group.as_deref()).or(parsed_rg);
            let subscription_id = row
                .subscription_id
                .as_deref()
                .and_then(|value| value.parse::<SubscriptionId>().ok())
                .or(parsed_sub)
                .or(fallback_subscription);
            let location = non_empty(row.location.as_deref()).or_else(|| {
                resource_id
                    .as_deref()
                    .and_then(|id| resource_locations.get(&id.to_ascii_lowercase()).cloned())
            });

            let resource_key = resource_id
                .as_deref()
                .map(str::to_ascii_lowercase)
                .unwrap_or_else(|| resource.to_ascii_lowercase());

            let entry = grouped
                .entry((date.clone(), resource_key))
                .or_insert_with(|| ResourceAccumulator {
                    date,
                    resource,
                    resource_id: resource_id.clone(),
                    resource_type: resource_type.clone(),
                    location: location.clone(),
                    resource_group: resource_group.clone(),
                    subscription_id,
                    currency: row.currency.trim().to_owned(),
                    total_cost: 0.0,
                    meters: HashMap::new(),
                });

            entry.total_cost += row.cost;
            if entry.currency.is_empty() && !row.currency.trim().is_empty() {
                entry.currency = row.currency.trim().to_owned();
            }
            if entry.resource_id.is_none() {
                entry.resource_id = resource_id;
            }
            if entry.resource_type.is_none() {
                entry.resource_type = resource_type;
            }
            if entry.location.is_none() {
                entry.location = location;
            }
            if entry.resource_group.is_none() {
                entry.resource_group = resource_group;
            }
            if entry.subscription_id.is_none() {
                entry.subscription_id = subscription_id;
            }

            let service_name =
                non_empty(row.service_name.as_deref()).unwrap_or_else(|| "—".to_owned());
            let service_tier =
                non_empty(row.service_tier.as_deref()).unwrap_or_else(|| "—".to_owned());
            let meter = non_empty(row.meter.as_deref()).unwrap_or_else(|| "—".to_owned());
            let meter_key = (
                service_name.to_ascii_lowercase(),
                service_tier.to_ascii_lowercase(),
                meter.to_ascii_lowercase(),
            );
            let meter_entry =
                entry
                    .meters
                    .entry(meter_key)
                    .or_insert((service_name, service_tier, meter, 0.0));
            meter_entry.3 += row.cost;
        }

        let mut output: Vec<Self> = grouped
            .into_iter()
            .map(|((date_key, res_key), acc)| {
                let resource_target = acc
                    .resource_id
                    .as_deref()
                    .filter(|id| id.starts_with('/'))
                    .map(|id| PortalTabTarget::from_arm_scope(&ScopeImpl::from(id)));
                let resource_group_target =
                    build_resource_group_id(acc.subscription_id, acc.resource_group.as_deref());
                let mut meters: Vec<CostAnalysisMeterRow> = acc
                    .meters
                    .into_values()
                    .map(
                        |(service_name, service_tier, meter, amount)| CostAnalysisMeterRow {
                            service_name,
                            service_tier,
                            meter,
                            cost: CostAmountDisplay::new(amount, acc.currency.clone()),
                        },
                    )
                    .collect();
                meters.sort_by(|a, b| {
                    b.cost
                        .amount
                        .total_cmp(&a.cost.amount)
                        .then_with(|| a.service_name.cmp(&b.service_name))
                        .then_with(|| a.meter.cmp(&b.meter))
                });
                let meter_count = meters.len();
                Self {
                    row_key: format!("{date_key}::{res_key}"),
                    date: acc.date,
                    resource: acc.resource,
                    resource_id: acc.resource_id,
                    resource_target,
                    resource_type: acc.resource_type.unwrap_or_else(|| "—".to_owned()),
                    location: acc.location.unwrap_or_else(|| "—".to_owned()),
                    resource_group: acc.resource_group.unwrap_or_else(|| "—".to_owned()),
                    resource_group_target,
                    cost: CostAmountDisplay::new(acc.total_cost, acc.currency),
                    meter_count,
                    meters,
                }
            })
            .collect();

        output.sort_by(|a, b| {
            b.date
                .cmp(&a.date)
                .then_with(|| b.cost.amount.total_cmp(&a.cost.amount))
                .then_with(|| a.resource.cmp(&b.resource))
        });

        output
    }
}

fn non_empty(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
