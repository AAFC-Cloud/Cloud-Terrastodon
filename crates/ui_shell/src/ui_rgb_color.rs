use eframe::egui::Color32;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Persisted sRGB color value for UI theme customization.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
pub struct UiRgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl UiRgbColor {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    #[must_use]
    pub const fn from_color32(color: Color32) -> Self {
        Self {
            r: color.r(),
            g: color.g(),
            b: color.b(),
        }
    }

    #[must_use]
    pub const fn to_color32(self) -> Color32 {
        Color32::from_rgb(self.r, self.g, self.b)
    }
}

impl fmt::Display for UiRgbColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

impl FromStr for UiRgbColor {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
        ensure!(
            hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "Expected a 6-digit hex color like #0078D4, got {value:?}"
        );
        let r = u8::from_str_radix(&hex[0..2], 16)?;
        let g = u8::from_str_radix(&hex[2..4], 16)?;
        let b = u8::from_str_radix(&hex[4..6], 16)?;
        Ok(Self { r, g, b })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip_preserves_channels() -> eyre::Result<()> {
        let color: UiRgbColor = "#0078D4".parse()?;
        assert_eq!(color, UiRgbColor::new(0, 120, 212));
        assert_eq!(color.to_string(), "#0078D4");
        assert_eq!(UiRgbColor::from_color32(color.to_color32()), color);
        assert!("not-a-color".parse::<UiRgbColor>().is_err());
        Ok(())
    }
}
