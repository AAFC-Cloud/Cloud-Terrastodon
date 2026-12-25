use facet::Facet;
use jiff::Timestamp;

/// A durable step in one document's timeline. The scene index names an
/// immutable payload. Undo, redo and restore append a step pointing to a
/// prior payload and never erase a branch.
#[derive(Clone, Debug, Facet, PartialEq, Eq)]
pub struct CanvasRevision {
    pub number: u64,
    pub saved_at: Timestamp,
    pub change: String,
    pub scene: u64,
    pub undo: Option<u64>,
    pub redo: Option<u64>,
}

cloud_terrastodon_registry::register_thing!(CanvasRevision);
