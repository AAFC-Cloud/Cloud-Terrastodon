use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Strongly-typed UI display locale supporting English and French.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum Locale {
    #[default]
    En,
    Fr,
}

impl Locale {
    pub const ALL: [Self; 2] = [Self::En, Self::Fr];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
        }
    }

    #[must_use]
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Fr => "Français",
        }
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for Locale {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en-ca" | "en-gb" | "english" => Ok(Self::En),
            "fr" | "fr-ca" | "fr-fr" | "french" | "francais" | "français" => Ok(Self::Fr),
            other => Err(eyre::eyre!("Unknown locale {other:?}; expected en or fr")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_and_french_aliases() -> eyre::Result<()> {
        assert_eq!("en".parse::<Locale>()?, Locale::En);
        assert_eq!("en-CA".parse::<Locale>()?, Locale::En);
        assert_eq!("fr".parse::<Locale>()?, Locale::Fr);
        assert_eq!("Français".parse::<Locale>()?, Locale::Fr);
        assert!("de".parse::<Locale>().is_err());
        Ok(())
    }
}
