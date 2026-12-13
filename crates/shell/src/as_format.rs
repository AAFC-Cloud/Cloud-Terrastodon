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
    /// The value's terminal text renderer.
    Text,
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
            Self::Tree => "tree",
            Self::Rich => "rich",
        }
    }
}

cloud_terrastodon_registry::register_thing!(AsFormat);
