use cloud_terrastodon_shell::agent_chat::ChatGate;
use cloud_terrastodon_shell::agent_chat::ChatToolCall;
/// Whether a retained result was sent to the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AgentChatToolResultStatus {
    AwaitingApproval,
    Shared,
    Shortened,
    SizeNotice,
    Withheld,
    TooLarge {
        allowance_tokens: u64,
        actual_tokens: u64,
        actual_tokens_capped: bool,
        runner_headroom_tokens: u64,
    },
}

impl AgentChatToolResultStatus {
    pub(super) fn disclosure(call: Option<&ChatToolCall>, sent: &str, differs: bool) -> Self {
        if call.is_some_and(|c| c.disclosure == ChatGate::Denied) {
            return Self::Withheld;
        }
        if let Some((allowance_tokens, runner_headroom_tokens)) =
            call.and_then(|c| c.withheld_budget)
        {
            return Self::TooLarge {
                allowance_tokens,
                runner_headroom_tokens,
                actual_tokens_capped: false,
                actual_tokens: super::estimate_text_tokens::estimate_text_tokens(
                    call.and_then(ChatToolCall::local_text).unwrap_or_default(),
                ),
            };
        }
        if sent.starts_with("Output withheld (about ") && sent.contains("allowance ") {
            Self::SizeNotice
        } else if sent == "Output withheld by policy" || sent.starts_with("Output withheld: ") {
            Self::Withheld
        } else if differs {
            Self::Shortened
        } else {
            Self::Shared
        }
    }
    pub(super) fn tooltip(self) -> &'static str {
        match self {
            Self::Shared => "The full output was sent to the model.",
            Self::Withheld => "Policy or review withheld the output from the model.",
            Self::Shortened => "The model received a shortened copy of the output.",
            Self::TooLarge { .. } | Self::SizeNotice => {
                "Only a size notice was sent to the model. The full output stays local."
            }
            Self::AwaitingApproval => "Output sharing awaits approval.",
        }
    }
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::AwaitingApproval => "Awaiting approval",
            Self::Shared => "Sent to model",
            Self::Shortened => "Shortened for model",
            Self::SizeNotice => "Withheld for size (notice only)",
            Self::Withheld => "Withheld",
            Self::TooLarge { .. } => "Withheld for size (notice only)",
        }
    }
}
