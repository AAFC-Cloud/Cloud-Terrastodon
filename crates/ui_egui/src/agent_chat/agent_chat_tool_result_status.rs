/// Whether a retained result was sent to the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentChatToolResultStatus {
    AwaitingApproval,
    Shared,
    Withheld,
    TooLarge { allowance_bytes: usize },
    Unavailable,
    Cancelled,
}

impl AgentChatToolResultStatus {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::AwaitingApproval => "Awaiting approval",
            Self::Shared => "Shared with model",
            Self::Withheld => "Kept private",
            Self::TooLarge { .. } => "Too large to share",
            Self::Unavailable => "Sharing unavailable",
            Self::Cancelled => "Sharing cancelled",
        }
    }
}
