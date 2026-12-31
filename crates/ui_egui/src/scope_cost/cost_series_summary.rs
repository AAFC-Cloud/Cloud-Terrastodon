/// Metadata and total spend for one named series (or the rolled-up `Others` bucket).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CostSeriesSummary {
    pub label: String,
    pub total_cost: f64,
    pub is_others: bool,
}
