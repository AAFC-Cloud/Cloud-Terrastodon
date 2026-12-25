use super::CanvasId;
use super::CanvasRevision;
use super::CanvasViewport;
use crate::ExcalidrawElementId;
use facet::Facet;
use std::path::PathBuf;

/// Current library entry. Navigating only updates the view and selection,
/// leaving the edit timestamp and the undo chain untouched.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasSummary {
    pub id: CanvasId,
    pub title: String,
    pub source: Option<PathBuf>,
    pub revision: CanvasRevision,
    pub elements: usize,
    pub viewport: CanvasViewport,
    pub selection: Vec<ExcalidrawElementId>,
    pub warnings: Vec<String>,
}

cloud_terrastodon_registry::register_thing!(CanvasSummary);
