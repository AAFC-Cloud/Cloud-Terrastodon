/// A single date point along the Cost Analysis actual or forecasted time series.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CostDailyPoint {
    pub date: String,
    pub daily_cost: f64,
    pub cumulative_cost: f64,
    pub is_forecast: bool,
    pub confidence_lower: Option<f64>,
    pub confidence_upper: Option<f64>,
}
