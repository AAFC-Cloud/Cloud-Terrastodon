use super::agent_chat_reply_stopped::AgentChatReplyStopped;
use eyre::Result;

/// Authorization for a reviewed operation and whether the turn should continue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AgentChatReviewDecision<T = ()> {
    Approve(T),
    DenyAndContinue { reason: Option<String> },
    DenyAndStop { reason: Option<String> },
}

impl<T> AgentChatReviewDecision<T> {
    pub(super) fn deny_and_continue(reason: Option<String>) -> Self {
        Self::DenyAndContinue {
            reason: normalize_deny_reason(reason),
        }
    }

    pub(super) fn deny_and_stop(reason: Option<String>) -> Self {
        Self::DenyAndStop {
            reason: normalize_deny_reason(reason),
        }
    }

    pub(super) fn deny_reason(&self) -> Option<&str> {
        match self {
            Self::Approve(_) => None,
            Self::DenyAndContinue { reason } | Self::DenyAndStop { reason } => reason.as_deref(),
        }
    }

    pub(super) fn into_outcome(self) -> Result<Result<T, Option<String>>> {
        match self {
            Self::Approve(value) => Ok(Ok(value)),
            Self::DenyAndContinue { reason } => Ok(Err(normalize_deny_reason(reason))),
            Self::DenyAndStop { reason } => Err(AgentChatReplyStopped {
                reason: normalize_deny_reason(reason),
            }
            .into()),
        }
    }
}

pub(super) fn normalize_deny_reason(reason: Option<String>) -> Option<String> {
    reason.and_then(|text| {
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    })
}
