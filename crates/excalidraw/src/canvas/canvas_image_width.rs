use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// A finite positive display width in world units. Keep the raw value
/// private so callers cannot bypass validation after parsing.
#[derive(Clone, Copy, Debug, Facet, PartialEq, PartialOrd)]
#[facet(proxy = f64)]
pub struct CanvasImageWidth(f64);

impl CanvasImageWidth {
    pub(super) const ICON: Self = Self(80.);

    pub fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for CanvasImageWidth {
    type Error = Report;

    fn try_from(value: f64) -> Result<Self> {
        ensure!(
            value.is_finite() && value > 0.,
            "Choose a positive image width"
        );
        Ok(Self(value))
    }
}

impl From<&CanvasImageWidth> for f64 {
    fn from(value: &CanvasImageWidth) -> Self {
        value.get()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasImageWidth);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_must_be_positive_on_the_wire_and_in_memory() -> Result<()> {
        let parsed: CanvasImageWidth = facet_json::from_str("0.125")?;
        assert_eq!(parsed.get(), 0.125);
        assert_eq!(facet_json::to_string(&parsed)?, "0.125");
        for value in [0., -1., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(CanvasImageWidth::try_from(value).is_err());
        }
        for invalid in ["-2", "0", "-0.0", "1e999"] {
            assert!(facet_json::from_str::<CanvasImageWidth>(invalid).is_err());
        }
        Ok(())
    }
}
