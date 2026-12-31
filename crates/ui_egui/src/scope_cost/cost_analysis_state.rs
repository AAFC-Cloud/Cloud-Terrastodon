use crate::portal_resource_scope::PortalResourceScope;
use crate::scope_cost::cost_analysis_filter::CostAnalysisFilter;
use crate::scope_cost::cost_analysis_query_key::CostAnalysisQueryKey;
use crate::scope_cost::cost_chart_kind::CostChartKind;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use crate::scope_cost::cost_period_key::CostPeriodKey;
use cloud_terrastodon_azure::CostManagementExportType;
use cloud_terrastodon_azure::CostManagementQueryTimePeriod;
use cloud_terrastodon_azure::CostManagementTimeframeType;
use jiff::ZonedDateTime;
use jiff::civil::Date;
use std::time::Instant;

/// Interactive control state for the Cost Analysis blade at a single Azure scope.
#[derive(Clone, Debug)]
pub(crate) struct CostAnalysisState {
    pub timeframe: CostManagementTimeframeType,
    pub custom_from_input: String,
    pub custom_to_input: String,
    pub applied_custom_from: Option<Date>,
    pub applied_custom_to: Option<Date>,
    pub custom_date_error: Option<String>,
    pub group_by: CostGroupByOption,
    pub granularity: CostGranularityOption,
    pub chart: CostChartKind,
    pub cost_type: CostManagementExportType,
    pub filter: CostAnalysisFilter,
    pub copied_feedback_until: Option<Instant>,
}

impl Default for CostAnalysisState {
    fn default() -> Self {
        let today = ZonedDateTime::now().date();
        let start = today.first_of_month();
        Self {
            timeframe: CostManagementTimeframeType::BillingMonthToDate,
            custom_from_input: start.to_string(),
            custom_to_input: today.to_string(),
            applied_custom_from: Some(start),
            applied_custom_to: Some(today),
            custom_date_error: None,
            group_by: CostGroupByOption::None,
            granularity: CostGranularityOption::Accumulated,
            chart: CostChartKind::Area,
            cost_type: CostManagementExportType::ActualCost,
            filter: CostAnalysisFilter::default(),
            copied_feedback_until: None,
        }
    }
}

impl CostAnalysisState {
    pub const TIMEFRAMES: [CostManagementTimeframeType; 6] = [
        CostManagementTimeframeType::BillingMonthToDate,
        CostManagementTimeframeType::MonthToDate,
        CostManagementTimeframeType::TheLastBillingMonth,
        CostManagementTimeframeType::TheLastMonth,
        CostManagementTimeframeType::WeekToDate,
        CostManagementTimeframeType::Custom,
    ];

    pub const COST_TYPES: [CostManagementExportType; 2] = [
        CostManagementExportType::ActualCost,
        CostManagementExportType::AmortizedCost,
    ];

    #[must_use]
    pub const fn timeframe_label(timeframe: CostManagementTimeframeType) -> &'static str {
        match timeframe {
            CostManagementTimeframeType::BillingMonthToDate => "Billing month to date",
            CostManagementTimeframeType::MonthToDate => "Month to date",
            CostManagementTimeframeType::TheLastBillingMonth => "Last billing month",
            CostManagementTimeframeType::TheLastMonth => "Last month",
            CostManagementTimeframeType::WeekToDate => "Week to date",
            CostManagementTimeframeType::Custom => "Custom",
        }
    }

    #[must_use]
    pub const fn cost_type_label(cost_type: CostManagementExportType) -> &'static str {
        match cost_type {
            CostManagementExportType::ActualCost => "Actual cost",
            CostManagementExportType::AmortizedCost => "Amortized cost",
            CostManagementExportType::Usage => "Usage",
        }
    }

    /// Build the cache key for the currently applied timeframe and cost metric.
    #[must_use]
    pub fn period_key(&self, scope: &PortalResourceScope) -> CostPeriodKey {
        let (custom_from, custom_to) = if self.timeframe == CostManagementTimeframeType::Custom {
            (self.applied_custom_from, self.applied_custom_to)
        } else {
            (None, None)
        };
        CostPeriodKey {
            scope: scope.clone(),
            timeframe: self.timeframe,
            custom_from,
            custom_to,
            cost_type: self.cost_type,
        }
    }

    /// Build the cache key for the primary usage rows query.
    #[must_use]
    pub fn query_key(&self, scope: &PortalResourceScope) -> CostAnalysisQueryKey {
        CostAnalysisQueryKey {
            period: self.period_key(scope),
            grouping_bucket: self.group_by.query_bucket(),
        }
    }

    /// Parse and validate the user's custom `YYYY-MM-DD` start and end dates.
    pub fn apply_custom_dates(&mut self) -> bool {
        let from = self.custom_from_input.trim().parse::<Date>();
        let to = self.custom_to_input.trim().parse::<Date>();
        match (from, to) {
            (Ok(from), Ok(to)) => match CostManagementQueryTimePeriod::from_dates(from, to) {
                Ok(_) => {
                    self.applied_custom_from = Some(from);
                    self.applied_custom_to = Some(to);
                    self.custom_date_error = None;
                    true
                }
                Err(error) => {
                    self.custom_date_error = Some(error.to_string());
                    false
                }
            },
            (Err(_), _) => {
                self.custom_date_error = Some("Start date must use YYYY-MM-DD format.".to_owned());
                false
            }
            (_, Err(_)) => {
                self.custom_date_error = Some("End date must use YYYY-MM-DD format.".to_owned());
                false
            }
        }
    }

    /// Whether a Cost Management Forecast query is applicable to this timeframe.
    #[must_use]
    pub fn supports_forecast(&self) -> bool {
        match self.timeframe {
            CostManagementTimeframeType::BillingMonthToDate
            | CostManagementTimeframeType::MonthToDate
            | CostManagementTimeframeType::WeekToDate => true,
            CostManagementTimeframeType::TheLastBillingMonth
            | CostManagementTimeframeType::TheLastMonth => false,
            CostManagementTimeframeType::Custom => self
                .applied_custom_to
                .is_some_and(|end| end >= ZonedDateTime::now().date()),
        }
    }
}
