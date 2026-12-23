use crate::ModelBackendMessage;
use crate::ModelBackendUsage;
use facet::Facet;

/// One streamed event emitted by a CTMP model backend during a chat turn.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ModelBackendChatFrame {
    /// Incremental assistant text or thinking tokens.
    Delta {
        #[facet(default)]
        content: String,
        #[facet(default)]
        thinking: Option<String>,
    },
    /// Completed assistant message including any tool calls and token measurements.
    Done {
        message: Box<ModelBackendMessage>,
        #[facet(default)]
        done_reason: Option<String>,
        #[facet(default)]
        usage: Option<ModelBackendUsage>,
    },
}
