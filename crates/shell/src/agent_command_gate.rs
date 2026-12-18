use crate::AgentApprovalRule;
use crate::AgentShellCommand;

/// Restrictions applied before an agent can rely on its profile defaults.
/// A saved Ask can be answered by a reusable grant. An interactive command
/// requires a fresh answer. Neither can override a denial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentCommandGate {
    Deny,
    RequireReview,
    SkipDefaults,
}

impl AgentCommandGate {
    pub(crate) fn for_command(
        command: &AgentShellCommand,
        saved: Option<AgentApprovalRule>,
    ) -> Option<Self> {
        match saved {
            Some(AgentApprovalRule::Deny) => Some(Self::Deny),
            _ if command.requires_interactive_approval() => Some(Self::RequireReview),
            Some(AgentApprovalRule::Ask) => Some(Self::SkipDefaults),
            Some(AgentApprovalRule::Allow) | None => None,
        }
    }
}
