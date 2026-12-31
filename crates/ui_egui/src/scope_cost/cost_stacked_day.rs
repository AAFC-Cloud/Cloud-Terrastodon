/// Stacked series values for one date (or single `Total` period) aligned with
/// [`CostStackedSeries::series`](crate::scope_cost::cost_stacked_series::CostStackedSeries::series).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CostStackedDay {
    pub date: String,
    pub total_cost: f64,
    pub segments: Vec<f64>,
}
