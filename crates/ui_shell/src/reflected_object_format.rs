use facet::Facet;

/// Display format for an expanded reflected table row's inner object inspector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum ReflectedObjectFormat {
    /// Custom host-provided summary panel (available only when a table supplies custom details).
    Summary,
    /// Recursive table-within-a-table showing each field's column name, data type, and value.
    #[default]
    Rich,
    /// Pretty-printed redacted JSON representation of the reflected object.
    Json,
    /// The selected row rendered by Facet Pretty.
    FacetPretty,
}

impl ReflectedObjectFormat {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Summary => "Summary",
            Self::Rich => "Rich",
            Self::Json => "JSON",
            Self::FacetPretty => "Facet Pretty",
        }
    }
}
