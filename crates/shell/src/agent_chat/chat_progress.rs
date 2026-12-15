use super::*;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatProgress {
    Steered,
    Replaced {
        call: ChatCallId,
        expression: String,
    },
    Requested(OllamaChatBody),
    Generated {
        #[facet(default)]
        measurement: Option<ChatMeasurement>,
        assistant: ChatMessage,
        ids: Vec<ChatCallId>,
    },
    Failed(String),
    Validated(Vec<ChatReviewStage>),
    Rejected(String),
    Execution(ChatGate),
    Dispatched,
    Bound(Box<ChatBinding>),
    PrivateBinding,
    Revalidated(Vec<ChatReviewStage>),
    Finished(ChatOutcome),
    Limited {
        outcome: ChatOutcome,
        max_share_tokens: u64,
    },
    Disclosure(ChatGate),
    Replied(ChatMessage),
    /// Persist the actual decision, since limits may change after disclosure.
    WithheldForSize {
        reply: ChatMessage,
        allowance: u64,
        headroom: u64,
    },
    Review {
        call: ChatCallId,
        revision: u64,
        choice: ChatReviewChoice,
    },
    Decision {
        call: ChatCallId,
        revision: u64,
        allow: bool,
    },
    Superseded(Vec<ChatMessage>),
    Cancelled,
    Interrupted,
}
