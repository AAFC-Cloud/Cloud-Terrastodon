use super::ChatCallId;
use super::ChatMessageId;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatState {
    Idle,
    AwaitingInference { message_id: ChatMessageId },
    Inferring,
    Proposed(ChatCallId),
    Validated(ChatCallId),
    AwaitingApproval { call: ChatCallId, revision: u64 },
    Ready(ChatCallId),
    Executing(ChatCallId),
    ReviewingOutput(ChatCallId),
    AwaitingDisclosure { call: ChatCallId, revision: u64 },
    Replying(ChatCallId),
    Failed(String),
    Cancelled,
    Interrupted,
}
impl ChatState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::AwaitingInference { .. } => "Waiting for model",
            Self::Inferring => "Generating",
            Self::Proposed(_) => "Tool proposed",
            Self::Validated(_) => "Tool validated",
            Self::AwaitingApproval { .. } => "Awaiting approval",
            Self::Ready(_) => "Ready",
            Self::Executing(_) => "Running tool",
            Self::ReviewingOutput(_) => "Reviewing result",
            Self::AwaitingDisclosure { .. } => "Awaiting sharing decision",
            Self::Replying(_) => "Returning result",
            Self::Failed(_) => "Failed",
            Self::Cancelled => "Cancelled",
            Self::Interrupted => "Interrupted",
        }
    }
    pub fn blocked(&self) -> bool {
        matches!(
            self,
            Self::AwaitingApproval { .. } | Self::AwaitingDisclosure { .. }
        )
    }
    pub fn terminal(&self) -> bool {
        matches!(
            self,
            Self::Idle | Self::Failed(_) | Self::Cancelled | Self::Interrupted
        )
    }
}
