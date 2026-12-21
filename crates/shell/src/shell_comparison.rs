use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::VNumber;
use facet_value::Value;
use std::cmp::Ordering;

/// Comparisons shared by row expressions and `is` predicates.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ShellComparison {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl ShellComparison {
    pub(crate) fn parse_prefix(input: &str) -> Option<(Self, &str)> {
        [
            ("==", Self::Eq),
            ("!=", Self::Ne),
            ("<=", Self::Le),
            (">=", Self::Ge),
            ("<", Self::Lt),
            (">", Self::Gt),
        ]
        .into_iter()
        .find_map(|(symbol, op)| input.strip_prefix(symbol).map(|right| (op, right)))
    }

    pub(crate) fn matches(self, left: &Value, right: &Value) -> Result<bool> {
        if matches!(self, Self::Eq | Self::Ne) {
            return Ok((left == right) == (self == Self::Eq));
        }
        ensure!(
            left.value_type() == right.value_type(),
            "ordering requires values of the same type",
        );
        let order =
            Self::ordering(left, right).ok_or_else(|| eyre!("these values cannot be ordered"))?;
        Ok(matches!(
            (self, order),
            (Self::Lt | Self::Le, Ordering::Less)
                | (Self::Gt | Self::Ge, Ordering::Greater)
                | (Self::Le | Self::Ge, Ordering::Equal)
        ))
    }

    pub(crate) fn ordering(left: &Value, right: &Value) -> Option<Ordering> {
        let order = left.partial_cmp(right)?;
        if order.is_eq()
            && let (Some(left), Some(right)) = (left.as_number(), right.as_number())
            && left.is_float() != right.is_float()
        {
            // Facet rounds integers to f64 for mixed comparisons. Break ties
            // against the exact integer represented by the float.
            return Some(if left.is_float() {
                Self::compare_integer_to_float(right, left.to_f64_lossy()).reverse()
            } else {
                Self::compare_integer_to_float(left, right.to_f64_lossy())
            });
        }
        Some(order)
    }

    fn compare_integer_to_float(integer: &VNumber, float: f64) -> Ordering {
        if float < 0.0 {
            return integer
                .to_i128()
                .map_or(Ordering::Greater, |value| value.cmp(&(float as i128)));
        }
        // u128::MAX rounds up to 2^128 as f64.
        if float >= u128::MAX as f64 {
            return Ordering::Less;
        }
        integer
            .to_u128()
            .map_or(Ordering::Less, |value| value.cmp(&(float as u128)))
    }
}

cloud_terrastodon_registry::register_thing!(ShellComparison);
