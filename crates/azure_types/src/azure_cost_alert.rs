use crate::AzureCostAlertProperties;
use arbitrary::Arbitrary;
use facet::Facet;

/// An Azure Cost Management alert resource.
///
/// Official reference:
/// [Alerts - List (2021-10-01) `Alert`](https://learn.microsoft.com/en-us/rest/api/cost-management/alerts/list?view=rest-cost-management-2021-10-01#alert).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureCostAlert {
    pub id: String,
    pub name: String,
    #[facet(rename = "type")]
    pub kind: String,
    #[facet(rename = "eTag", default)]
    pub e_tag: Option<String>,
    pub properties: AzureCostAlertProperties,
}

cloud_terrastodon_registry::register_thing!(AzureCostAlert);
cloud_terrastodon_registry::register_arbitrary!(AzureCostAlert);
