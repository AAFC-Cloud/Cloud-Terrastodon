use crate::ArbitraryJson;
use crate::CostManagementQueryResultProperties;
use facet::Facet;

/// Raw tabular result returned by the Azure Cost Management Forecast API.
///
/// Official reference:
/// [Forecast - Usage (2023-11-01) `ForecastResult`](https://learn.microsoft.com/en-us/rest/api/cost-management/forecast/usage?view=rest-cost-management-2023-11-01#forecastresult).
#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureCostForecastResult {
    #[facet(rename = "eTag", default)]
    pub e_tag: Option<String>,
    pub id: String,
    #[facet(default)]
    pub location: Option<String>,
    pub name: String,
    pub properties: CostManagementQueryResultProperties,
    #[facet(default)]
    pub sku: Option<String>,
    #[facet(default)]
    pub tags: Option<ArbitraryJson>,
    #[facet(rename = "type")]
    pub kind: String,
}

cloud_terrastodon_registry::register_thing!(AzureCostForecastResult);
