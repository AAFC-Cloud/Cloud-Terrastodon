use crate::scope_cost::cost_amount_display::CostAmountDisplay;
use facet::Facet;

/// One nested meter line item displayed beneath an expanded resource row in Cost Analysis Table view.
#[derive(Clone, Debug, PartialEq, Facet)]
pub(crate) struct CostAnalysisMeterRow {
    pub service_name: String,
    pub service_tier: String,
    pub meter: String,
    pub cost: CostAmountDisplay,
}
