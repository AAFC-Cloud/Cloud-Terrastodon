use super::ChatMessageId;
use super::QueuedMessage;
use crate::CommandProfileId;
use cloud_terrastodon_ollama_types::OllamaModelName;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatChange {
    Created {
        model: OllamaModelName,
        #[facet(default)]
        profile: CommandProfileId,
        title: String,
        system_prompt: String,
    },
    Enqueued(QueuedMessage),
    Renamed(crate::AgentChatThreadTitle),
    Model(OllamaModelName),
    Permissions {
        profile: CommandProfileId,
    },
    Delivered(ChatMessageId),
    Edit(super::ChatEdit),
    Commit {
        draft: super::ChatContextDraftId,
        revision: u32,
    },
    Driver(Option<crate::NotebookId>),
    Progress(super::ChatProgress),
    Limits(super::ChatLimits),
    ReplaceContext(Vec<super::ChatMessage>),
    Paused,
    Resumed,
}

impl ChatChange {
    /// Describe what changed even when the set of messages stayed the same.
    pub(super) fn describe(&self, before: &super::ChatState) -> &'static str {
        use super::ChatEdit as E;
        use super::ChatGate;
        use super::ChatOutcome;
        use super::ChatProgress as P;
        use super::ChatReviewChoice as Review;
        use super::ChatState;
        match self {
            Self::Created { .. } => "Chat created",
            Self::Enqueued(_) => "Message queued",
            Self::Delivered(_) => "Message added to context",
            Self::Renamed(_) => "Title changed",
            Self::Model(_) => "Model changed",
            Self::Permissions { .. } => "Permissions changed",
            Self::Driver(Some(_)) => "Notebook driver attached",
            Self::Driver(None) => "Notebook driver released",
            Self::Limits(_) => "Limits changed",
            Self::Paused => "Chat paused",
            Self::Resumed => "Chat resumed",
            Self::Commit { .. } | Self::ReplaceContext(_)
                if matches!(before, ChatState::Executing(_)) =>
            {
                "Context replacement scheduled"
            }
            Self::Commit { .. } | Self::ReplaceContext(_) => "Context replaced",
            Self::Edit(edit) => match edit {
                E::DraftCreated(_) => "Draft created",
                E::DraftUpdated { .. } => "Draft edited",
                E::DraftRemoved(_) => "Draft removed",
                E::QueueReordered { .. } => "Queue reordered",
                E::QueueDequeued { .. } => "Message returned to drafts",
                E::QueueEnqueued { .. } => "Draft queued",
                E::QueueCancelled { .. } => "Delivery cancelled",
                E::ContextDraftCreated(_) => "Context draft created",
                E::ContextDraftUpdated { .. } => "Context draft edited",
                E::ContextDraftRemoved(_) => "Context draft removed",
                E::ContextCommitted(_) => "Context commit recorded",
                E::ForkCreated(_) => "Chat forked",
            },
            Self::Progress(progress) => match progress {
                P::Steered => "Steering message applied",
                P::Replaced { .. } => "Tool proposal changed",
                P::Requested(_) | P::RequestMetadata { .. } => "Model request prepared",
                P::Generated { ids, .. } if ids.is_empty() => "Assistant reply added",
                P::Generated { .. } => "Model requested tools",
                P::Failed(_) => "Model request failed",
                P::Validated(_) => "Command checked",
                P::Revalidated(_) => "Command checked again",
                P::Rejected(_) => "Command rejected",
                P::Execution(ChatGate::Pending { .. }) => "Execution approval requested",
                P::Execution(ChatGate::Denied) => "Execution denied by policy",
                P::Execution(_) => "Execution allowed by policy",
                P::Dispatched => "Command dispatched",
                P::Bound(_) => "Pipeline input bound",
                P::PrivateBinding => "Private input detected",
                P::Finished(outcome) | P::Limited { outcome, .. } => match outcome {
                    ChatOutcome::Failed(_) => "Command failed",
                    ChatOutcome::Succeeded(_) => "Command succeeded",
                    _ => "Command finished",
                },
                P::Disclosure(ChatGate::Pending { .. }) => "Sharing approval requested",
                P::Disclosure(ChatGate::Denied) => "Sharing denied by policy",
                P::Disclosure(_) => "Sharing allowed by policy",
                P::Review {
                    choice: Review::Retry,
                    ..
                } => "Review requested again",
                P::Review {
                    choice: Review::Share | Review::ShareDenialRule,
                    ..
                } => "Sharing approved",
                P::Review {
                    choice: Review::Run { .. },
                    ..
                } => "Execution approved",
                P::Decision { allow, .. } => match (
                    matches!(before, ChatState::AwaitingDisclosure { .. }),
                    allow,
                ) {
                    (true, true) => "Sharing approved",
                    (true, false) => "Result withheld",
                    (false, true) => "Execution approved",
                    (false, false) => "Execution denied",
                },
                P::Review {
                    choice: Review::Deny { .. },
                    ..
                } if matches!(before, ChatState::AwaitingDisclosure { .. }) => "Result withheld",
                P::Review {
                    choice: Review::Deny { .. },
                    ..
                } => "Execution denied",
                P::Replied(_) => "Tool reply recorded",
                P::WithheldForSize { .. } => "Result withheld for size",
                P::Superseded(_) => "Tool requests superseded",
                P::Cancelled => "Cancellation recorded",
                P::Interrupted => "Execution interrupted",
            },
        }
    }
}
