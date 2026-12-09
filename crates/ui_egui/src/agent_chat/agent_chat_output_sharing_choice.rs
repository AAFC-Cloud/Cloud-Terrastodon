use cloud_terrastodon_shell::AgentApprovalRule;

/// How the final output of an approved pipeline should be handled after execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AgentChatOutputSharingChoice {
    /// Share the pipeline's output with the model automatically (within the byte budget).
    ShareAutomatically,
    /// Pause after execution so the user can inspect the output before sharing it.
    ReviewBeforeSharing,
}

impl AgentChatOutputSharingChoice {
    pub(super) const fn default_for_rule(rule: AgentApprovalRule) -> Self {
        match rule {
            AgentApprovalRule::Allow => Self::ShareAutomatically,
            AgentApprovalRule::Ask | AgentApprovalRule::Deny => Self::ReviewBeforeSharing,
        }
    }

    /// Combine two per-call output-sharing choices monotonically so a request
    /// to review output before sharing always wins over automatic sharing.
    pub(super) const fn stricter(self, other: Self) -> Self {
        match (self, other) {
            (Self::ReviewBeforeSharing, _) | (_, Self::ReviewBeforeSharing) => {
                Self::ReviewBeforeSharing
            }
            (Self::ShareAutomatically, Self::ShareAutomatically) => Self::ShareAutomatically,
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::ShareAutomatically => "Share output",
            Self::ReviewBeforeSharing => "Review output first",
        }
    }
}
