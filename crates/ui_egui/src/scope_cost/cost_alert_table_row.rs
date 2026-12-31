use crate::scope_cost::cost_formatting::normalize_display_date;
use cloud_terrastodon_azure::AzureCostAlert;
use facet::Facet;
use std::sync::Arc;

/// Projected row for the Cost Alerts `ReflectedTable`.
#[derive(Clone, Debug, Facet)]
pub(crate) struct CostAlertTableRow {
    pub id: String,
    pub status: String,
    pub source: String,
    pub category: String,
    pub entity: String,
    pub description: String,
    pub created: String,
    pub closed: String,
    pub alert: Arc<AzureCostAlert>,
}

impl CostAlertTableRow {
    #[must_use]
    pub fn from_alerts(alerts: &[AzureCostAlert]) -> Vec<Self> {
        alerts
            .iter()
            .map(|alert| {
                let props = &alert.properties;
                let category = props
                    .definition
                    .as_ref()
                    .and_then(|definition| {
                        definition
                            .category
                            .as_deref()
                            .or(definition.kind.as_deref())
                    })
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or("—")
                    .to_owned();
                let entity = props
                    .cost_entity_id
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or(&alert.name)
                    .to_owned();
                Self {
                    id: alert.id.clone(),
                    status: non_empty_or_dash(props.status.as_deref()),
                    source: non_empty_or_dash(props.source.as_deref()),
                    category,
                    entity,
                    description: non_empty_or_dash(props.description.as_deref()),
                    created: normalize_display_date(props.creation_time.as_deref()),
                    closed: normalize_display_date(props.close_time.as_deref()),
                    alert: Arc::new(alert.clone()),
                }
            })
            .collect()
    }
}

fn non_empty_or_dash(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map_or_else(|| "—".to_owned(), str::to_owned)
}
