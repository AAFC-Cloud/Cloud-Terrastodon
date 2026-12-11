use crate::NotebookEventKind;
use crate::NotebookRevision;
use cloud_terrastodon_execution::ExecutionOrigin;
use facet::Facet;
use jiff::Timestamp;

/// One immutable append-only event in a Notebook's revision history.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookEvent {
    pub revision: NotebookRevision,
    pub timestamp: Timestamp,
    pub actor: ExecutionOrigin,
    pub kind: NotebookEventKind,
}

cloud_terrastodon_registry::register_thing!(NotebookEvent);
