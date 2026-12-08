use crate::AgentApprovalRule;
use cloud_terrastodon_auth_types::AgentDefaultRules;
use facet::Facet;

const DEFAULT_MAX_RESULT_BYTES: usize = 16 * 1024;
const DEFAULT_UNKNOWN_CONTEXT_BYTES: usize = 2 * 1024;

/// Saved controls for sharing tool results and reviewing Agent Chat actions.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
pub struct AgentChatSettings {
    /// Maximum serialized JSON bytes that can be shared for one result.
    #[facet(default = DEFAULT_MAX_RESULT_BYTES)]
    pub max_result_bytes: usize,
    /// Shared byte allowance between model responses when the runner context is unknown.
    #[facet(default = DEFAULT_UNKNOWN_CONTEXT_BYTES)]
    pub unknown_context_bytes: usize,
    /// Require approval at otherwise automatic gates.
    #[facet(default)]
    pub force_approval: bool,
    /// Permit shell reads and transformations only.
    #[facet(default)]
    pub read_only: bool,
    /// Independently configurable argument rules shipped with Agent Chat.
    #[facet(default)]
    pub default_rules: AgentDefaultRules,
}

impl Default for AgentChatSettings {
    fn default() -> Self {
        Self {
            max_result_bytes: DEFAULT_MAX_RESULT_BYTES,
            unknown_context_bytes: DEFAULT_UNKNOWN_CONTEXT_BYTES,
            force_approval: false,
            read_only: false,
            default_rules: AgentDefaultRules::default(),
        }
    }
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
