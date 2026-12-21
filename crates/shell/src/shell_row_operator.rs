use crate::ShellComparison;
use eyre::Result;
use eyre::eyre;
use facet_value::VNumber;
use facet_value::Value;

/// A binary operation on row values.
#[derive(Clone, Copy)]
pub(crate) enum ShellRowOperator {
    Add,
    Compare(ShellComparison),
}

impl ShellRowOperator {
    pub(crate) const DELIMITERS: &[char] = &['+', '=', '!', '<', '>'];

    pub(crate) fn parse_prefix(input: &str) -> Option<(Self, &str)> {
        if let Some(right) = input.strip_prefix('+') {
            return Some((Self::Add, right));
        }
        ShellComparison::parse_prefix(input).map(|(op, right)| (Self::Compare(op), right))
    }

    pub(crate) fn evaluate(self, left: Value, right: Value) -> Result<Value> {
        match self {
            Self::Add => Self::evaluate_addition(&left, &right),
            Self::Compare(op) => Ok(Value::from(op.matches(&left, &right)?)),
        }
    }

    fn evaluate_addition(left: &Value, right: &Value) -> Result<Value> {
        let integer = |value: &Value| {
            value
                .as_number()
                .filter(|number| !number.is_float())
                .and_then(VNumber::to_i128)
                .ok_or_else(|| eyre!("row addition requires signed 128-bit integers"))
        };
        integer(left)?
            .checked_add(integer(right)?)
            .map(Value::from)
            .ok_or_else(|| eyre!("row addition overflowed a signed 128-bit integer"))
    }
}
