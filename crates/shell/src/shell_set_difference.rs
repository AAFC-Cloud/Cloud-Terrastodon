use facet::Facet;
use facet_value::Value;

/// First unmatched entries on either side of a set comparison.
/// Keyed comparisons retain each original row.
#[derive(Debug, PartialEq, Eq, Facet)]
pub struct ShellSetDifference {
    /// Expected values missing from the input.
    pub missing: Vec<Value>,
    /// Input values absent from the expected set.
    pub unexpected: Vec<Value>,
}
