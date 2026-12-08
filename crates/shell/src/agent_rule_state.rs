use facet::Facet;

/// The user's decision about a particular revision of a rule.
#[derive(Debug, Default, Clone, Copy, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AgentRuleState {
    Enabled,
    Disabled,
    #[default]
    DisabledAwaitingReview,
}

impl AgentRuleState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Enabled => "Enabled",
            Self::Disabled => "Disabled",
            Self::DisabledAwaitingReview => "Awaiting review",
        }
    }
}
