#[cfg(feature = "arbitrary")]
use arbitrary::Arbitrary;
use facet::Facet;

/// The representation requested through `--output-format`.
#[derive(Facet, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "arbitrary", derive(Arbitrary))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OutputFormat {
    #[default]
    Text,
    /// Terminal text preserving ANSI escape sequences (colors, links, styling).
    Ansi,
    Json,
    /// Show the underlying data with Facet's pretty printer (`facet-pretty` or `facet`).
    #[facet(alias = "facet")]
    FacetPretty,
    /// Select text for an interactive terminal and JSON for redirected stdout.
    Auto,
}

impl OutputFormat {
    /// Resolve `auto` or an omitted format to text for terminals and JSON for pipes.
    #[must_use]
    pub const fn resolve(requested_format: Option<Self>, stdout_is_terminal: bool) -> Self {
        match requested_format {
            Some(Self::Text) => Self::Text,
            Some(Self::Ansi) => Self::Ansi,
            Some(Self::Json) => Self::Json,
            Some(Self::FacetPretty) => Self::FacetPretty,
            Some(Self::Auto) | None if stdout_is_terminal => Self::Text,
            Some(Self::Auto) | None => Self::Json,
        }
    }
}

cloud_terrastodon_registry::register_thing!(OutputFormat);
