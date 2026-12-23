use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::OutputPresentation;
use facet::Facet;

/// A display format accepted by the unified `as` command.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AsFormat {
    /// Pretty-printed JSON.
    Json,
    /// Facet's pretty printer.
    Facet,
    /// Plain terminal text with ANSI escape sequences stripped when piped or shared with models.
    Text,
    /// Terminal text preserving raw ANSI escape sequences (colors, OSC 8 hyperlinks, styling).
    Ansi,
    /// A reflected tree.
    Tree,
    /// An interactive table or other structured view when available.
    Rich,
}

impl AsFormat {
    /// Resolve this format to the presentation used by [`cloud_terrastodon_app::CliOutput`].
    pub const fn presentation(self) -> OutputPresentation {
        match self {
            Self::Json => OutputPresentation::Terminal(OutputFormat::Json),
            Self::Facet => OutputPresentation::Terminal(OutputFormat::FacetPretty),
            Self::Text => OutputPresentation::Terminal(OutputFormat::Text),
            Self::Ansi => OutputPresentation::Terminal(OutputFormat::Ansi),
            Self::Tree => OutputPresentation::Tree,
            Self::Rich => OutputPresentation::Rich,
        }
    }

    /// The command-line spelling of this format.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Facet => "facet",
            Self::Text => "text",
            Self::Ansi => "ansi",
            Self::Tree => "tree",
            Self::Rich => "rich",
        }
    }
}

cloud_terrastodon_registry::register_thing!(AsFormat);
