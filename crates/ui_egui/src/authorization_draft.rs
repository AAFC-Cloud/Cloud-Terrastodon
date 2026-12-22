use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ReviewResponseDraft;
use cloud_terrastodon_shell::RulePhase;
use cloud_terrastodon_shell::agent_chat::ChatReviewChoice;

/// The typed answer currently being edited. An execution grant and the
/// choice to share a completed tool result are independent responses.
#[derive(Clone, Eq, PartialEq)]
pub(crate) enum AuthorizationDraft {
    Execution(Box<ReviewResponseDraft>),
    Share,
    Withhold { reason: Option<String>, stop: bool },
}

impl AuthorizationDraft {
    pub fn disclosure(share: bool, reason: &str, stop: bool) -> Self {
        if share {
            Self::Share
        } else {
            Self::Withhold {
                reason: (!reason.trim().is_empty()).then(|| reason.trim().to_owned()),
                stop,
            }
        }
    }

    pub fn phase(&self) -> RulePhase {
        match self {
            Self::Execution(_) => RulePhase::Admission,
            Self::Share | Self::Withhold { .. } => RulePhase::Disclosure,
        }
    }

    pub fn disclosure_choice(&self) -> Option<ChatReviewChoice> {
        match self {
            Self::Execution(_) => None,
            Self::Share => Some(ChatReviewChoice::Share),
            Self::Withhold { reason, stop } => Some(ChatReviewChoice::Deny {
                reason: reason.clone(),
                stop: *stop,
            }),
        }
    }

    pub fn output(&self) -> CliOutput {
        match self {
            Self::Execution(draft) => CliOutput::facet(draft.as_ref().clone()),
            Self::Share => CliOutput::facet(ChatReviewChoice::Share),
            Self::Withhold { reason, stop } => CliOutput::facet(ChatReviewChoice::Deny {
                reason: reason.clone(),
                stop: *stop,
            }),
        }
    }
}
