use crate::AzureCostAlert;
use crate::VecDefaultNullProxy;
use arbitrary::Arbitrary;
use facet::Facet;

/// One page returned by Azure Cost Management `Alerts - List`.
///
/// Official reference:
/// [Alerts - List (2021-10-01) `AlertsResult`](https://learn.microsoft.com/en-us/rest/api/cost-management/alerts/list?view=rest-cost-management-2021-10-01#alertsresult).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureCostAlertListResponse {
    #[facet(default, proxy = VecDefaultNullProxy<AzureCostAlert>)]
    pub value: Vec<AzureCostAlert>,
    #[facet(default)]
    pub next_link: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureCostAlertListResponse);
cloud_terrastodon_registry::register_arbitrary!(AzureCostAlertListResponse);
