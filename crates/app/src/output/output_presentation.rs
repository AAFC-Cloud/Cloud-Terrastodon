use super::OutputFormat;

/// A command's preferred view of its result. The underlying value is still available to pipelines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OutputPresentation {
    Terminal(OutputFormat),
    Tree,
    Rich,
}

impl OutputPresentation {
    /// Resolve the display hint for an output surface that writes text or JSON.
    pub const fn terminal_format(self) -> Option<OutputFormat> {
        match self {
            Self::Terminal(format) => Some(format),
            Self::Tree => Some(OutputFormat::FacetPretty),
            Self::Rich => None,
        }
    }
}
