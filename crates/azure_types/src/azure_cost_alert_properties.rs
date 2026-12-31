use crate::ArbitraryJson;
use crate::AzureCostAlertDefinition;
use arbitrary::Arbitrary;
use facet::Facet;

/// Properties of an Azure Cost Management alert.
///
/// Official reference:
/// [Alerts - List (2021-10-01) `AlertProperties`](https://learn.microsoft.com/en-us/rest/api/cost-management/alerts/list?view=rest-cost-management-2021-10-01#alertproperties).
///
/// Timestamps such as `close_time` and `status_modification_time` are preserved as strings
/// because Azure emits offset-free sentinel strings like `"0001-01-01T00:00:00"` for active alerts.
/// Alert `details` vary by alert type (budget, credit, quota, anomaly) and remain [`ArbitraryJson`].
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureCostAlertProperties {
    #[facet(default)]
    pub definition: Option<AzureCostAlertDefinition>,
    #[facet(default)]
    pub description: Option<String>,
    #[facet(default)]
    pub source: Option<String>,
    #[facet(default)]
    pub details: Option<ArbitraryJson>,
    #[facet(default)]
    pub cost_entity_id: Option<String>,
    #[facet(default)]
    pub status: Option<String>,
    #[facet(default)]
    pub creation_time: Option<String>,
    #[facet(default)]
    pub close_time: Option<String>,
    #[facet(default)]
    pub modification_time: Option<String>,
    #[facet(default)]
    pub status_modification_user_name: Option<String>,
    #[facet(default)]
    pub status_modification_time: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureCostAlertProperties);
cloud_terrastodon_registry::register_arbitrary!(AzureCostAlertProperties);
