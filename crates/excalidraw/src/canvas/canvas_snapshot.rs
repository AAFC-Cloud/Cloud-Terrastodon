use super::CanvasDocument;
use super::CanvasSummary;

/// The base revision for a local edit and its prepared, shareable content.
#[derive(Clone, Debug)]
pub struct CanvasSnapshot {
    pub summary: CanvasSummary,
    pub document: CanvasDocument,
}
