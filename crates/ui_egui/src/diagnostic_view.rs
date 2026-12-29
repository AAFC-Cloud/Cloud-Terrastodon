use facet::Facet;

/// Session navigation contains only positions, never response contents or file paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum DiagnosticView {
    Details,
    Artifacts,
    Inspection,
    Entry { attempt: usize, index: usize },
}

impl DiagnosticView {
    pub fn title(self) -> &'static str {
        match self {
            Self::Details => "Diagnostic details",
            Self::Artifacts | Self::Entry { .. } => "Execution artifacts",
            Self::Inspection => "Inspection",
        }
    }
}
