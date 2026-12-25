use super::CanvasSummary;
use facet::Facet;

/// Managed drawings in last-edit order. Individual read failures stay
/// visible without obscuring unrelated drawings or changing any files.
#[derive(Clone, Default, Debug, Facet)]
pub struct CanvasInventory {
    pub documents: Vec<CanvasSummary>,
    pub errors: Vec<String>,
}

cloud_terrastodon_registry::register_thing!(CanvasInventory);
