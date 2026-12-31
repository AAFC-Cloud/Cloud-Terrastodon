use crate::AgentChatThreadId;
use crate::agent_chat::AgentChatDraftListArgs;
use crate::agent_chat::AgentChatLimitsShowArgs;
use crate::agent_chat::AgentChatShowArgs;
use crate::agent_chat::AgentChatTranscriptArgs;
use crate::format_shell_command;
use eyre::Result;
use facet::Facet;

/// Read-only chat locations. No message, draft contents or grants are part of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[repr(u8)]
pub enum ChatInspection {
    Conversation,
    Drafts,
    ModelContext,
    Limits,
}

impl ChatInspection {
    pub(crate) fn command(self, chat_id: AgentChatThreadId) -> Result<String> {
        match self {
            Self::Conversation => format_shell_command(
                "ct agent chat show".to_owned(),
                &AgentChatShowArgs {
                    chat_id,
                    revision: None,
                },
            ),
            Self::Drafts => format_shell_command(
                "ct agent chat draft list".to_owned(),
                &AgentChatDraftListArgs { chat_id },
            ),
            Self::ModelContext => format_shell_command(
                "ct agent chat transcript".to_owned(),
                &AgentChatTranscriptArgs {
                    chat_id,
                    revision: None,
                    mode: None,
                    message: Vec::new(),
                    request: false,
                    omit_tools: false,
                },
            ),
            Self::Limits => format_shell_command(
                "ct agent chat limits show".to_owned(),
                &AgentChatLimitsShowArgs {
                    chat_id,
                    draft: None,
                },
            ),
        }
    }
}
