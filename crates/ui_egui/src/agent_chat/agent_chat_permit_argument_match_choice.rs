use facet::Facet;

/// Whether a permit or saved shell rule requires structurally equivalent
/// arguments or matches any arguments for the operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatPermitArgumentMatchChoice {
    /// Match only invocations whose canonical arguments are structurally equivalent to this command.
    #[default]
    EquivalentArguments,
    /// Match invocations of this operation with any arguments.
    AnyArguments,
}

impl AgentChatPermitArgumentMatchChoice {
    pub(super) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::EquivalentArguments),
            1 => Some(Self::AnyArguments),
            _ => None,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::EquivalentArguments => "Equivalent arguments",
            Self::AnyArguments => "Any arguments",
        }
    }
}
