/// The selected decision policy for a tool or one allowed shell command.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum AgentApprovalRule {
    #[default]
    Ask,
    Allow,
    Deny,
}

impl AgentApprovalRule {
    pub(super) const ALL: [Self; 3] = [Self::Ask, Self::Allow, Self::Deny];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Allow => "Allow for this window",
            Self::Deny => "Deny",
        }
    }
}
