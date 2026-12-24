use crate::reflected_value::ReflectedValue;
use facet::Def;
use facet::DynValueKind;

/// Coarse value category inferred from Facet reflection to offer relevant column presentations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReflectedValueKind {
    Timestamp,
    Numeric,
    Compound,
    Text,
    #[default]
    Other,
}

impl ReflectedValueKind {
    /// Classify a reflected cell value after unwrapping `Option` and smart pointers.
    #[must_use]
    pub fn of(value: ReflectedValue<'_>) -> Self {
        let Some(value) = value.table_value() else {
            return Self::Other;
        };
        if value.as_timestamp().is_some() {
            return Self::Timestamp;
        }
        if value.as_i128().is_some() || value.as_f64().is_some() {
            return Self::Numeric;
        }
        if let Ok(dynamic) = value.peek().into_dynamic_value() {
            return match dynamic.kind() {
                DynValueKind::Number => Self::Numeric,
                DynValueKind::String => Self::Text,
                DynValueKind::Array | DynValueKind::Object => Self::Compound,
                _ => Self::Other,
            };
        }
        if value.is_complex() {
            return Self::Compound;
        }
        if matches!(value.peek().shape().def, Def::Scalar)
            || ReflectedValue::scalar_proxy_text(value.peek()).is_some()
        {
            return Self::Text;
        }
        Self::Other
    }
}
