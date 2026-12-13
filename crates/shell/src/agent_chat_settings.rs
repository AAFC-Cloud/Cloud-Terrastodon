use crate::AgentApprovalRule;
use facet::Facet;

pub const DEFAULT_MAX_RESULT_TOKENS: usize = 4_096;
pub const DEFAULT_UNKNOWN_CONTEXT_TOKENS: usize = 2_048;

/// Saved controls for sharing tool results and reviewing Agent Chat actions.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
pub struct AgentChatSettings {
    /// Maximum estimated tokens that can be shared for one result.
    #[facet(default = DEFAULT_MAX_RESULT_TOKENS)]
    pub max_result_tokens: usize,
    /// Shared token allowance between model responses when the runner context is unknown.
    #[facet(default = DEFAULT_UNKNOWN_CONTEXT_TOKENS)]
    pub unknown_context_tokens: usize,
    /// Require approval at otherwise automatic gates.
    #[facet(default)]
    pub force_approval: bool,
    /// Permit shell reads and transformations only.
    #[facet(default)]
    pub read_only: bool,
}

impl AgentChatSettings {
    pub(crate) fn effective_rule(self, rule: AgentApprovalRule) -> AgentApprovalRule {
        if self.force_approval && rule == AgentApprovalRule::Allow {
            AgentApprovalRule::Ask
        } else {
            rule
        }
    }
}

impl Default for AgentChatSettings {
    fn default() -> Self {
        Self {
            max_result_tokens: DEFAULT_MAX_RESULT_TOKENS,
            unknown_context_tokens: DEFAULT_UNKNOWN_CONTEXT_TOKENS,
            force_approval: false,
            read_only: false,
        }
    }
}
