use crate::CostManagementExportType;
use crate::CostManagementFunctionType;
use crate::CostManagementQueryAggregation;
use crate::CostManagementQueryDataset;
use crate::CostManagementQueryDatasetGranularityType;
use crate::CostManagementQueryTimePeriod;
use crate::CostManagementTimeframeType;
use arbitrary::Arbitrary;
use arbitrary::Unstructured;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashMap;

/// Request body for Azure Cost Management Forecast queries.
///
/// Official reference:
/// [Forecast - Usage (2023-11-01) `ForecastDefinition`](https://learn.microsoft.com/en-us/rest/api/cost-management/forecast/usage?view=rest-cost-management-2023-11-01#forecastdefinition).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementForecastDefinition {
    #[facet(rename = "type")]
    pub kind: CostManagementExportType,
    pub timeframe: CostManagementTimeframeType,
    /// Required only when `timeframe` is [`CostManagementTimeframeType::Custom`].
    #[facet(rename = "timePeriod", default, skip_serializing_if = Option::is_none)]
    pub time_period: Option<CostManagementQueryTimePeriod>,
    pub dataset: CostManagementQueryDataset,
    #[facet(
        rename = "includeActualCost",
        default,
        skip_serializing_if = Option::is_none
    )]
    pub include_actual_cost: Option<bool>,
    #[facet(
        rename = "includeFreshPartialCost",
        default,
        skip_serializing_if = Option::is_none
    )]
    pub include_fresh_partial_cost: Option<bool>,
}

impl CostManagementForecastDefinition {
    /// Construct a Cost Management forecast request body for a timeframe and granularity.
    pub fn new(
        kind: CostManagementExportType,
        timeframe: CostManagementTimeframeType,
        time_period: Option<CostManagementQueryTimePeriod>,
        granularity: CostManagementQueryDatasetGranularityType,
        include_actual_cost: bool,
        include_fresh_partial_cost: bool,
    ) -> Result<Self> {
        if timeframe == CostManagementTimeframeType::Custom {
            ensure!(
                time_period.is_some(),
                "custom Cost Management forecasts require an explicit time period"
            );
        }
        Ok(Self {
            kind,
            timeframe,
            time_period: (timeframe == CostManagementTimeframeType::Custom)
                .then_some(time_period)
                .flatten(),
            dataset: CostManagementQueryDataset {
                granularity,
                aggregation: HashMap::from([(
                    "totalCost".to_string(),
                    CostManagementQueryAggregation {
                        name: "Cost".to_string(),
                        function: CostManagementFunctionType::Sum,
                    },
                )]),
                configuration: None,
                filter: None,
                grouping: None,
                sorting: None,
            },
            include_actual_cost: Some(include_actual_cost),
            include_fresh_partial_cost: Some(include_fresh_partial_cost),
        })
    }
}

impl<'a> Arbitrary<'a> for CostManagementForecastDefinition {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<Self> {
        let timeframe: CostManagementTimeframeType = u.arbitrary()?;
        let time_period = if timeframe == CostManagementTimeframeType::Custom {
            Some(u.arbitrary()?)
        } else {
            None
        };
        Ok(Self {
            kind: u.arbitrary()?,
            timeframe,
            time_period,
            dataset: u.arbitrary()?,
            include_actual_cost: u.arbitrary()?,
            include_fresh_partial_cost: u.arbitrary()?,
        })
    }
}

cloud_terrastodon_registry::register_thing!(CostManagementForecastDefinition);
cloud_terrastodon_registry::register_arbitrary!(CostManagementForecastDefinition);
