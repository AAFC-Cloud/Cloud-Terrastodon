use super::agent_chat_deny_draft::AgentChatDenyDraft;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use cloud_terrastodon_shell::AgentApprovalRule;
use facet::Facet;

/// Top-level drafted user response to a pending Agent Chat pipeline approval request.
///
/// Permit-only options (output sharing and per-stage grants) exist only under
/// [`Self::Permit`], while denial follow-up and reason exist only under
/// [`Self::Deny`].
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case", traits(Default))]
#[repr(u8)]
pub(super) enum AgentChatPipelineResponseDraft {
    /// Permit the command pipeline to execute.
    Permit {
        /// How to handle the pipeline output after execution.
        after_running: AgentChatOutputSharingChoice,
    },
    /// Deny the command pipeline without executing it.
    Deny(AgentChatDenyDraft),
}

impl Default for AgentChatPipelineResponseDraft {
    fn default() -> Self {
        Self::Permit {
            after_running: AgentChatOutputSharingChoice::ShareAutomatically,
        }
    }
}

impl AgentChatPipelineResponseDraft {
    pub(super) fn default_for_tool_result_rule(tool_result_rule: AgentApprovalRule) -> Self {
        Self::Permit {
            after_running: AgentChatOutputSharingChoice::default_for_rule(tool_result_rule),
        }
    }

    pub(super) const fn is_permit(&self) -> bool {
        matches!(self, Self::Permit { .. })
    }
}
