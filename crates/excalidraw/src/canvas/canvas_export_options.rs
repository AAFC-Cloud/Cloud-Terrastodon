use facet::Facet;

/// Explicit format tradeoffs. Images are flattened by default. Embedding
/// includes the complete source, including hidden records and original files.
#[derive(Clone, Copy, Debug, Default, Facet)]
pub struct CanvasExportOptions {
    pub allow_lossy: bool,
    pub embed_scene: bool,
    pub current_view: bool,
    pub scale: Option<f64>,
}

cloud_terrastodon_registry::register_thing!(CanvasExportOptions);
