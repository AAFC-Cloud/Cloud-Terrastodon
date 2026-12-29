use facet::Facet;

/// What produced the output or diagnostic being considered for model disclosure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ResultDisclosureOutcomeKind {
    /// The command executed and produced a value or terminal output.
    #[default]
    Output,
    /// The command was authorized and ran, then returned a runtime error.
    ExecutionError,
    /// The pipeline could not be parsed, validated, or admitted before execution.
    PrepareError,
    /// A prepared command was blocked by policy or a reviewer.
    PolicyDenied,
}

impl ResultDisclosureOutcomeKind {
    /// Human-readable label describing the disclosure outcome kind.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Output => "Output",
            Self::ExecutionError => "Execution error",
            Self::PrepareError => "Prepare error",
            Self::PolicyDenied => "Execution denied",
        }
    }
}

cloud_terrastodon_registry::register_thing!(ResultDisclosureOutcomeKind);
