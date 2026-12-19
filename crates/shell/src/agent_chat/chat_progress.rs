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
    /// Legacy journals included the entire request.
    Requested(OllamaChatBody),
    /// The conversation is already recorded by the preceding events.
    RequestMetadata {
        settings: OllamaChatBody,
        message_count: usize,
        image_count: usize,
    },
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
        #[facet(default)]
        reviewer: Option<cloud_terrastodon_execution::CallerPrincipal>,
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

impl ChatProgress {
    pub(super) fn request_metadata(body: &OllamaChatBody) -> Self {
        Self::RequestMetadata {
            settings: OllamaChatBody {
                messages: Vec::new(),
                model: body.model.clone(),
                stream: body.stream,
                tools: body.tools.clone(),
                options: body.options.clone(),
            },
            message_count: body.messages.len(),
            image_count: body.messages.iter().map(|m| m.images.len()).sum(),
        }
    }
}
