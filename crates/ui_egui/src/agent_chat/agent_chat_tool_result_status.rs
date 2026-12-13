/// Whether a retained result was sent to the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentChatToolResultStatus {
    AwaitingApproval,
    Shared,
    Withheld,
    TooLarge {
        allowance_tokens: u64,
        actual_tokens: u64,
        actual_tokens_capped: bool,
        runner_headroom_tokens: u64,
    },
    Unavailable,
    Cancelled,
}

impl AgentChatToolResultStatus {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::AwaitingApproval => "Awaiting approval",
            Self::Shared => "Shared with model",
            Self::Withheld => "Kept private",
            Self::TooLarge { .. } => "Withheld · too large for model",
            Self::Unavailable => "Sharing unavailable",
            Self::Cancelled => "Sharing cancelled",
        }
    }
}
