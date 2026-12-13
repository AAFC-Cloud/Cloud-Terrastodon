use facet::Facet;

/// Maximum number of invocations allowed under a scoped Agent Chat permit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatPermitCallBudgetChoice {
    /// Allow at most 1 invocation.
    Tries1,
    /// Allow at most 3 invocations.
    Tries3,
    /// Allow at most 10 invocations.
    Tries10,
    /// Allow at most 25 invocations.
    Tries25,
    /// Do not cap the number of invocations while the permit is active.
    #[default]
    Unlimited,
}

impl AgentChatPermitCallBudgetChoice {
    pub(super) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Tries1),
            1 => Some(Self::Tries3),
            2 => Some(Self::Tries10),
            3 => Some(Self::Tries25),
            4 => Some(Self::Unlimited),
            _ => None,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Tries1 => "1 try",
            Self::Tries3 => "3 tries",
            Self::Tries10 => "10 tries",
            Self::Tries25 => "25 tries",
            Self::Unlimited => "Unlimited",
        }
    }

    pub(super) const fn max_uses(self) -> Option<u64> {
        match self {
            Self::Tries1 => Some(1),
            Self::Tries3 => Some(3),
            Self::Tries10 => Some(10),
            Self::Tries25 => Some(25),
            Self::Unlimited => None,
        }
    }
}
