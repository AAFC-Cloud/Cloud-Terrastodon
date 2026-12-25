use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// A managed canvas has a nonblank display name. Original source names
/// and filenames are independent of this library label.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(proxy = String)]
pub struct CanvasTitle(String);

impl CanvasTitle {
    /// An empty optional field uses the displayed suggestion. Explicit
    /// names from the CLI and rename dialog must always stand on their own.
    pub fn with_fallback(input: &str, suggestion: &str) -> Result<Self> {
        if input.trim().is_empty() {
            suggestion.parse()
        } else {
            input.parse()
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CanvasTitle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CanvasTitle {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        let value = value.trim();
        ensure!(!value.is_empty(), "Give the canvas a name");
        Ok(Self(value.to_owned()))
    }
}

impl TryFrom<String> for CanvasTitle {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&CanvasTitle> for String {
    fn from(value: &CanvasTitle) -> Self {
        value.0.clone()
    }
}

cloud_terrastodon_registry::register_thing!(CanvasTitle);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_titles_keep_the_existing_string_wire_shape() -> Result<()> {
        let title: CanvasTitle = "  Team flow ✓  ".parse()?;
        assert_eq!(title.as_str(), "Team flow ✓");
        assert_eq!(
            facet_json::to_string(&title)?,
            facet_json::to_string(&title.as_str())?
        );
        assert_eq!(
            CanvasTitle::with_fallback("  Team flow ✓  ", "Untitled")?,
            title
        );
        assert!(CanvasTitle::with_fallback("", "  ").is_err());
        for blank in ["", "  ", "\r\n\t"] {
            assert_eq!(CanvasTitle::with_fallback(blank, title.as_str())?, title);
            assert!(blank.parse::<CanvasTitle>().is_err());
            assert!(facet_json::from_str::<CanvasTitle>(&facet_json::to_string(&blank)?).is_err());
        }
        Ok(())
    }
}
