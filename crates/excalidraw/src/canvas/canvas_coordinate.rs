use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// A finite world coordinate for canvas insertion. Keep the raw value
/// private so callers cannot bypass validation after parsing.
#[derive(Clone, Copy, Debug, Facet, PartialEq, PartialOrd)]
#[facet(proxy = f64)]
pub struct CanvasCoordinate(f64);

impl CanvasCoordinate {
    pub fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for CanvasCoordinate {
    type Error = Report;

    fn try_from(value: f64) -> Result<Self> {
        ensure!(value.is_finite(), "Canvas coordinates must be finite");
        Ok(Self(value))
    }
}

impl From<&CanvasCoordinate> for f64 {
    fn from(value: &CanvasCoordinate) -> Self {
        value.get()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasCoordinate);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_coordinates_remain_numbers_and_nonfinite_values_are_rejected() -> Result<()> {
        let parsed: CanvasCoordinate = facet_json::from_str("-7.25")?;
        assert_eq!(parsed.get(), -7.25);
        assert_eq!(facet_json::to_string(&parsed)?, "-7.25");
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(CanvasCoordinate::try_from(value).is_err());
        }
        assert!(facet_json::from_str::<CanvasCoordinate>("1e999").is_err());
        Ok(())
    }
}
