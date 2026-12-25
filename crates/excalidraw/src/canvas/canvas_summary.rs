use super::CanvasId;
use super::CanvasRevision;
use super::CanvasTitle;
use super::CanvasViewport;
use crate::ExcalidrawElementId;
use facet::Facet;
use jiff::Timestamp;
use std::cmp::Reverse;
use std::path::PathBuf;

/// Current library entry. Navigating only updates the view and selection,
/// leaving the edit timestamp and the undo chain untouched.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasSummary {
    pub id: CanvasId,
    pub title: CanvasTitle,
    pub source: Option<PathBuf>,
    pub revision: CanvasRevision,
    pub elements: usize,
    pub viewport: CanvasViewport,
    pub selection: Vec<ExcalidrawElementId>,
    pub warnings: Vec<String>,
}

impl CanvasSummary {
    /// Full scans and local row updates use the same stable ordering.
    pub fn recent_first(&self) -> Reverse<(Timestamp, CanvasId)> {
        Reverse((self.revision.saved_at, self.id))
    }

    /// A pane can be resized independently in two windows. Avoid treating a
    /// different layout alone as a competing edit or a reason to reload.
    pub fn same_head(&self, other: &Self) -> bool {
        if self.viewport.size == other.viewport.size {
            return self == other;
        }
        let mut adjusted = self.clone();
        adjusted.viewport.size = other.viewport.size;
        adjusted == *other
    }
}

cloud_terrastodon_registry::register_thing!(CanvasSummary);
