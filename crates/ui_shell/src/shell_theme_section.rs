use facet::Facet;

/// Resource navigation sections for a Theme resource detail view.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Facet)]
#[repr(u8)]
pub enum ShellThemeSection {
    #[default]
    Overview,
    Palette,
    Syntax,
    Typography,
    Json,
}

impl ShellThemeSection {
    pub const ALL: [Self; 5] = [
        Self::Overview,
        Self::Palette,
        Self::Syntax,
        Self::Typography,
        Self::Json,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Palette => "Palette",
            Self::Syntax => "Syntax",
            Self::Typography => "Typography & shape",
            Self::Json => "JSON",
        }
    }

    #[must_use]
    pub const fn cli_key(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Palette => "palette",
            Self::Syntax => "syntax",
            Self::Typography => "typography",
            Self::Json => "json",
        }
    }

    #[must_use]
    pub fn parse_cli(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "overview" => Some(Self::Overview),
            "palette" | "colors" => Some(Self::Palette),
            "syntax" | "code" => Some(Self::Syntax),
            "typography" | "fonts" | "shape" => Some(Self::Typography),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}
