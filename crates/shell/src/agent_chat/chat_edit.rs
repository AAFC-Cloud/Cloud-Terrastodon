use super::ChatContextCommit;
use super::ChatContextDraft;
use super::ChatContextDraftId;
use super::ChatDraft;
use super::ChatFork;
use crate::agent_chat::ChatDelivery;
use crate::agent_chat::ChatMessageId;
use facet::Facet;

/// A local, append-only change to drafts, the delivery queue, or context metadata.
///
/// These edits never replace the active model context. A context commit is
/// published separately through `ChatChange::ReplaceContext`.
#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatEdit {
    DraftCreated(ChatDraft),
    DraftUpdated {
        /// Revision the editor read before composing the replacement.
        expected_revision: u32,
        draft: ChatDraft,
    },
    DraftRemoved(ChatMessageId),
    /// Replace the queue order with an exact permutation of its current IDs.
    QueueReordered {
        order: Vec<ChatMessageId>,
    },
    /// Move one queued message back into drafts so later messages can proceed.
    QueueDequeued {
        message_id: ChatMessageId,
    },
    /// Make a finalized draft eligible for delivery at an explicit queue position.
    QueueEnqueued {
        message_id: ChatMessageId,
        delivery: ChatDelivery,
        position: Option<usize>,
    },
    /// Prevent delivery and retain the cancellation in the audit history.
    QueueCancelled {
        message_id: ChatMessageId,
    },
    ContextDraftCreated(ChatContextDraft),
    ContextDraftUpdated {
        expected_revision: u32,
        draft: ChatContextDraft,
    },
    ContextDraftRemoved(ChatContextDraftId),
    /// Metadata recorded after a context replacement was published.
    ContextCommitted(ChatContextCommit),
    ForkCreated(ChatFork),
}
