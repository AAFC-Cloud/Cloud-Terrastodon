use cloud_terrastodon_shell::AgentApprovalRule;
use facet::Facet;

/// How the final output of an approved pipeline should be handled after execution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatOutputSharingChoice {
    /// Share the command output with the model automatically (within the token budget).
    #[default]
    ShareAutomatically,
    /// Run the command, then pause so you can inspect the output before sharing it with the model.
    ReviewBeforeSharing,
}

impl AgentChatOutputSharingChoice {
    pub(super) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::ShareAutomatically),
            1 => Some(Self::ReviewBeforeSharing),
            _ => None,
        }
    }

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
