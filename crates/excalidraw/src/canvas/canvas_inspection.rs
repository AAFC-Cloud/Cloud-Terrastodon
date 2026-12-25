use super::CanvasDrawing;
use super::CanvasSnapshot;
use super::CanvasSummary;
use facet::Facet;

/// CLI inspection of one resource. Geometry, selection and viewport are
/// available without transmitting image data, permissions or executable tabs.
#[derive(Clone, Debug, Facet)]
pub struct CanvasInspection {
    pub summary: CanvasSummary,
    pub drawing: CanvasDrawing,
}

impl From<CanvasSnapshot> for CanvasInspection {
    fn from(snapshot: CanvasSnapshot) -> Self {
        Self {
            summary: snapshot.summary,
            drawing: snapshot.document.drawing().clone(),
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasInspection);
