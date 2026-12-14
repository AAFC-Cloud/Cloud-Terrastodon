use super::ChatContextDraftId;
use facet::Facet;
use jiff::Timestamp;

/// Audit record for a context replacement published from a detached draft.
#[derive(Clone, Debug, Facet)]
pub struct ChatContextCommit {
    pub draft_id: ChatContextDraftId,
    pub source_revision: u64,
    pub committed_at: Timestamp,
    /// True when the replacement is queued behind an active tool batch.
    pub deferred: bool,
}
