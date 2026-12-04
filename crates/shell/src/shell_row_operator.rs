use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_value::VNumber;
use facet_value::Value;
use std::cmp::Ordering;

/// A binary operation on row values.
#[derive(Clone, Copy)]
pub(crate) enum ShellRowOperator {
    Add,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl ShellRowOperator {
    pub(crate) const DELIMITERS: &[char] = &['+', '=', '!', '<', '>'];

    pub(crate) fn parse_prefix(input: &str) -> Option<(Self, &str)> {
        [
            ("==", Self::Equal),
            ("!=", Self::NotEqual),
            ("<=", Self::LessEqual),
            (">=", Self::GreaterEqual),
            ("<", Self::Less),
            (">", Self::Greater),
            ("+", Self::Add),
        ]
        .into_iter()
        .find_map(|(symbol, op)| input.strip_prefix(symbol).map(|right| (op, right)))
    }

    pub(crate) fn evaluate(self, left: Value, right: Value) -> Result<Value> {
        match self {
            Self::Add => Self::evaluate_addition(&left, &right),
            Self::Equal => Ok(Value::from(left == right)),
            Self::NotEqual => Ok(Value::from(left != right)),
            Self::Less => Ok(Value::from(Self::ordering(&left, &right)?.is_lt())),
            Self::LessEqual => Ok(Value::from(Self::ordering(&left, &right)?.is_le())),
            Self::Greater => Ok(Value::from(Self::ordering(&left, &right)?.is_gt())),
            Self::GreaterEqual => Ok(Value::from(Self::ordering(&left, &right)?.is_ge())),
        }
    }

    fn ordering(left: &Value, right: &Value) -> Result<Ordering> {
        ensure!(
            left.value_type() == right.value_type(),
            "row ordering requires values of the same type",
        );
        left.partial_cmp(right)
            .ok_or_else(|| eyre!("these row values cannot be ordered"))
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
