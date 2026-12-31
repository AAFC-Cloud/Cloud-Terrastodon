use crate::ArbitraryJson;
use crate::CostManagementGroupBy;
use arbitrary::Arbitrary;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use jiff::ZonedDateTime;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::HashMap;
use uuid::Uuid;

// https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01&tabs=HTTP#querydataset

impl CostManagementQueryDefinition {
    /// Construct a Cost Management query definition for a timeframe, granularity,
    /// and zero or more grouping dimensions.
    ///
    /// Official reference:
    /// [Query - Usage (2023-11-01) `QueryDefinition`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#querydefinition).
    pub fn new(
        kind: CostManagementExportType,
        timeframe: CostManagementTimeframeType,
        time_period: Option<CostManagementQueryTimePeriod>,
        granularity: CostManagementQueryDatasetGranularityType,
        group_by: &[CostManagementGroupBy],
    ) -> Result<Self> {
        if timeframe == CostManagementTimeframeType::Custom {
            ensure!(
                time_period.is_some(),
                "custom Cost Management queries require an explicit time period"
            );
        }
        let grouping = group_by
            .iter()
            .filter_map(CostManagementGroupBy::to_query_grouping)
            .collect::<Vec<_>>();
        ensure!(
            grouping.len() <= 2,
            "Azure Cost Management supports at most 2 grouping dimensions per query"
        );
        let sorting = match granularity {
            CostManagementQueryDatasetGranularityType::Daily
            | CostManagementQueryDatasetGranularityType::Monthly => {
                Some(vec![CostManagementQuerySorting {
                    direction: CostManagementQuerySortingDirection::Ascending,
                    name: "UsageDate".to_string(),
                }])
            }
            CostManagementQueryDatasetGranularityType::None => {
                Some(vec![CostManagementQuerySorting {
                    direction: CostManagementQuerySortingDirection::Descending,
                    name: "Cost".to_string(),
                }])
            }
        };
        Ok(Self {
            kind,
            dataset: CostManagementQueryDataset {
                granularity,
                aggregation: HashMap::from([(
                    "totalCost".to_string(),
                    CostManagementQueryAggregation {
                        name: "Cost".to_string(),
                        function: CostManagementFunctionType::Sum,
                    },
                )]),
                sorting,
                configuration: None,
                filter: None,
                grouping: (!grouping.is_empty()).then_some(grouping),
            },
            timeframe,
            time_period: (timeframe == CostManagementTimeframeType::Custom)
                .then_some(time_period)
                .flatten(),
        })
    }

    pub fn new_cost_total_this_month() -> Result<Self> {
        Ok(CostManagementQueryDefinition {
            kind: CostManagementExportType::ActualCost,
            dataset: CostManagementQueryDataset {
                granularity: CostManagementQueryDatasetGranularityType::None,
                aggregation: vec![(
                    "totalCost".to_string(),
                    CostManagementQueryAggregation {
                        name: "Cost".to_string(),
                        function: CostManagementFunctionType::Sum,
                    },
                )]
                .into_iter()
                .collect(),
                sorting: Some(vec![CostManagementQuerySorting {
                    direction: CostManagementQuerySortingDirection::Descending,
                    name: "Cost".to_string(),
                }]),
                configuration: None,
                filter: None,
                grouping: None,
            },
            timeframe: CostManagementTimeframeType::Custom,
            time_period: Some(CostManagementQueryTimePeriod::get_month_start_and_today_end()?),
        })
    }
    pub fn new_cost_by_day_this_month() -> Result<Self> {
        Ok(CostManagementQueryDefinition {
            kind: CostManagementExportType::ActualCost,
            dataset: CostManagementQueryDataset {
                granularity: CostManagementQueryDatasetGranularityType::Daily,
                aggregation: vec![(
                    "totalCost".to_string(),
                    CostManagementQueryAggregation {
                        name: "Cost".to_string(),
                        function: CostManagementFunctionType::Sum,
                    },
                )]
                .into_iter()
                .collect(),
                sorting: Some(vec![CostManagementQuerySorting {
                    direction: CostManagementQuerySortingDirection::Ascending,
                    name: "UsageDate".to_string(),
                }]),
                configuration: None,
                filter: None,
                grouping: None,
            },
            timeframe: CostManagementTimeframeType::Custom,
            time_period: Some(CostManagementQueryTimePeriod::get_month_start_and_today_end()?),
        })
    }
    pub fn new_cost_by_resource_group_this_month() -> Result<Self> {
        Ok(CostManagementQueryDefinition {
            kind: CostManagementExportType::ActualCost,
            dataset: CostManagementQueryDataset {
                granularity: CostManagementQueryDatasetGranularityType::None,
                aggregation: vec![(
                    "totalCost".to_string(),
                    CostManagementQueryAggregation {
                        name: "Cost".to_string(),
                        function: CostManagementFunctionType::Sum,
                    },
                )]
                .into_iter()
                .collect(),
                sorting: Some(vec![CostManagementQuerySorting {
                    direction: CostManagementQuerySortingDirection::Descending,
                    name: "Cost".to_string(),
                }]),
                configuration: None,
                filter: None,
                grouping: Some(vec![
                    CostManagementQueryGrouping {
                        kind: CostManagementQueryColumnType::Dimension,
                        name: "ResourceGroupName".to_string(),
                    },
                    CostManagementQueryGrouping {
                        kind: CostManagementQueryColumnType::Dimension,
                        name: "SubscriptionId".to_string(),
                    },
                ]),
            },
            timeframe: CostManagementTimeframeType::Custom,
            time_period: Some(CostManagementQueryTimePeriod::get_month_start_and_today_end()?),
        })
    }
}

impl CostManagementQueryTimePeriod {
    pub fn get_month_start_and_today_end() -> Result<Self> {
        let today = ZonedDateTime::now().date();
        Self::from_dates(today.first_of_month(), today)
    }

    /// Build a UTC inclusive day range `[from 00:00:00Z, to 23:59:59Z]`.
    pub fn from_dates(from: Date, to: Date) -> Result<Self> {
        ensure!(
            from <= to,
            "Cost Management time period start date ({from}) must be on or before end date ({to})"
        );
        Ok(CostManagementQueryTimePeriod {
            from: TimeZone::UTC.to_timestamp(from.at(0, 0, 0, 0))?,
            to: TimeZone::UTC.to_timestamp(to.at(23, 59, 59, 0))?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementErrorDetails {
    pub code: String,
    pub message: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementErrorResponse {
    pub error: CostManagementErrorDetails,
}

/// The type of cost data exported or queried.
///
/// [Query - Usage (2023-11-01) `ExportType`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#exporttype).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementExportType {
    ActualCost,
    AmortizedCost,
    Usage,
}

/// Aggregation function applied to a Cost Management column.
///
/// [Query - Usage (2023-11-01) `FunctionType`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#functiontype).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementFunctionType {
    Sum,
}

/// The granularity of rows in a Cost Management query or forecast.
///
/// [Query - Usage (2023-11-01) `GranularityType`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#granularitytype).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementQueryDatasetGranularityType {
    Daily,
    Monthly,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct CostManagementQueryAggregation {
    pub name: String,
    pub function: CostManagementFunctionType,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementQueryColumn {
    pub name: String,
    #[facet(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementQueryColumnType {
    Dimension,
    TagKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct CostManagementQueryComparisonExpression {
    pub name: String,
    pub operator: CostManagementQueryOperatorType,
    pub values: Vec<String>,
}

/// The specific configuration of data to include in a Cost Management query.
///
/// [Query - Usage (2023-11-01) `QueryDataset`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#querydataset).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementQueryDataset {
    pub granularity: CostManagementQueryDatasetGranularityType,
    pub aggregation: HashMap<String, CostManagementQueryAggregation>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub configuration: Option<QueryDatasetConfiguration>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub filter: Option<CostManagementQueryFilter>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub grouping: Option<Vec<CostManagementQueryGrouping>>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub sorting: Option<Vec<CostManagementQuerySorting>>,
}

impl<'a> Arbitrary<'a> for CostManagementQueryDataset {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        let granularity = u.arbitrary()?;
        let grouping = if u.arbitrary()? {
            let group_by: CostManagementGroupBy = u.arbitrary()?;
            group_by.to_query_grouping().map(|group| vec![group])
        } else {
            None
        };
        Ok(Self {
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
            grouping,
            sorting: None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct CostManagementQuerySorting {
    pub direction: CostManagementQuerySortingDirection,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementQuerySortingDirection {
    Descending,
    Ascending,
}

#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct QueryDatasetConfiguration {
    pub columns: Vec<String>,
}

/// The definition of a Cost Management query request body.
///
/// [Query - Usage (2023-11-01) `QueryDefinition`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#querydefinition).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementQueryDefinition {
    pub dataset: CostManagementQueryDataset,
    pub timeframe: CostManagementTimeframeType,
    #[facet(rename = "type")]
    pub kind: CostManagementExportType,
    /// Required only when `timeframe` is [`CostManagementTimeframeType::Custom`].
    #[facet(rename = "timePeriod", default, skip_serializing_if = Option::is_none)]
    pub time_period: Option<CostManagementQueryTimePeriod>,
}

impl<'a> Arbitrary<'a> for CostManagementQueryDefinition {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        let timeframe: CostManagementTimeframeType = u.arbitrary()?;
        let time_period = if timeframe == CostManagementTimeframeType::Custom {
            Some(u.arbitrary()?)
        } else {
            None
        };
        Ok(Self {
            dataset: u.arbitrary()?,
            timeframe,
            kind: u.arbitrary()?,
            time_period,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementQueryFilter {
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub and: Vec<CostManagementQueryFilter>,
    pub dimensions: CostManagementQueryComparisonExpression,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub or: Vec<CostManagementQueryFilter>,
    pub tags: CostManagementQueryComparisonExpression,
}

#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct CostManagementQueryGrouping {
    pub name: String,
    #[facet(rename = "type")]
    pub kind: CostManagementQueryColumnType,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementQueryOperatorType {
    In,
}

/// The raw tabular result returned by Cost Management Query API.
///
/// [Query - Usage (2023-11-01) `QueryResult`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#queryresult).
#[derive(Debug, Clone, Facet)]
pub struct CostManagementQueryResult {
    #[facet(rename = "eTag", default)]
    pub e_tag: Option<String>,
    pub id: String,
    #[facet(default)]
    pub location: Option<String>,
    pub name: Uuid,
    pub properties: CostManagementQueryResultProperties,
    #[facet(default)]
    pub sku: Option<String>,
    #[facet(default)]
    pub tags: Option<ArbitraryJson>,
    #[facet(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Facet)]
pub struct CostManagementQueryResultProperties {
    pub columns: Vec<CostManagementQueryColumn>,
    #[facet(rename = "nextLink", default)]
    pub next_link: Option<String>,
    pub rows: Vec<ArbitraryJson>,
}

/// Start and end timestamps for a custom Cost Management time period.
///
/// [Query - Usage (2023-11-01) `QueryTimePeriod`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#querytimeperiod).
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CostManagementQueryTimePeriod {
    pub from: Timestamp,
    pub to: Timestamp,
}

impl<'a> Arbitrary<'a> for CostManagementQueryTimePeriod {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        let [first, second]: [Timestamp; 2] = u.arbitrary()?;
        Ok(Self {
            from: first.min(second),
            to: first.max(second),
        })
    }
}

/// Predefined or custom time frame for pulling Cost Management data.
///
/// [Query - Usage (2023-11-01) `TimeframeType`](https://learn.microsoft.com/en-us/rest/api/cost-management/query/usage?view=rest-cost-management-2023-11-01#timeframetype).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[repr(C)]
pub enum CostManagementTimeframeType {
    BillingMonthToDate,
    Custom,
    MonthToDate,
    TheLastBillingMonth,
    TheLastMonth,
    WeekToDate,
}

cloud_terrastodon_registry::register_thing!(CostManagementQueryDefinition);
cloud_terrastodon_registry::register_arbitrary!(CostManagementQueryDefinition);
cloud_terrastodon_registry::register_thing!(CostManagementQueryResult);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_custom_query_omits_time_period_in_json() -> Result<()> {
        let query = CostManagementQueryDefinition::new(
            CostManagementExportType::ActualCost,
            CostManagementTimeframeType::BillingMonthToDate,
            None,
            CostManagementQueryDatasetGranularityType::Monthly,
            &[CostManagementGroupBy::ResourceGroup],
        )?;
        assert!(query.time_period.is_none());
        let json = facet_json::to_string(&query)?;
        assert!(
            !json.contains("timePeriod"),
            "unexpected timePeriod: {json}"
        );
        assert!(json.contains("\"Monthly\""), "expected Monthly: {json}");
        assert!(
            json.contains("\"ResourceGroupName\""),
            "expected ResourceGroupName grouping: {json}"
        );
        Ok(())
    }

    #[test]
    fn custom_query_rejects_missing_or_inverted_dates() -> Result<()> {
        assert!(
            CostManagementQueryDefinition::new(
                CostManagementExportType::ActualCost,
                CostManagementTimeframeType::Custom,
                None,
                CostManagementQueryDatasetGranularityType::Daily,
                &[],
            )
            .is_err()
        );
        let start = Date::constant(2026, 5, 10);
        let end = Date::constant(2026, 5, 1);
        assert!(CostManagementQueryTimePeriod::from_dates(start, end).is_err());
        let valid = CostManagementQueryTimePeriod::from_dates(end, start)?;
        assert!(valid.from <= valid.to);
        Ok(())
    }
}
