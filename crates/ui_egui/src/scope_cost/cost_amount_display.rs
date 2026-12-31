use crate::scope_cost::cost_formatting::format_currency;
use facet::Facet;

/// A monetary cost value paired with its currency code for numeric sorting and
/// localized symbol display in reflected tables.
#[derive(Clone, Debug, PartialEq, Facet)]
pub(crate) struct CostAmountDisplay {
    pub amount: f64,
    pub currency: String,
}

impl CostAmountDisplay {
    #[must_use]
    pub fn new(amount: f64, currency: impl Into<String>) -> Self {
        Self {
            amount,
            currency: currency.into(),
        }
    }

    #[must_use]
    pub fn formatted(&self) -> String {
        format_currency(self.amount, &self.currency)
    }

    /// Quantized numeric key (micro-units) so `ReflectedTable` sorts amounts numerically.
    #[must_use]
    pub fn sort_micro_units(&self) -> i128 {
        if self.amount.is_finite() {
            (self.amount * 1_000_000.0).round() as i128
        } else {
            i128::MIN
        }
    }
}
