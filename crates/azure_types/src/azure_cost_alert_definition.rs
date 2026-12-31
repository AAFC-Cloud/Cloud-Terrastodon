use arbitrary::Arbitrary;
use facet::Facet;

/// Classification criteria of an Azure Cost Management alert.
///
/// Official reference:
/// [Alerts - List (2021-10-01) `AlertPropertiesDefinition`](https://learn.microsoft.com/en-us/rest/api/cost-management/alerts/list?view=rest-cost-management-2021-10-01#alertpropertiesdefinition).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureCostAlertDefinition {
    #[facet(rename = "type", default)]
    pub kind: Option<String>,
    #[facet(default)]
    pub category: Option<String>,
    #[facet(default)]
    pub criteria: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureCostAlertDefinition);
cloud_terrastodon_registry::register_arbitrary!(AzureCostAlertDefinition);
