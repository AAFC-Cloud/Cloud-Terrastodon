use facet::Facet;

/// One line in local node coordinates. The same positions feed the editor,
/// the overview, the revision preview and both flat image exports.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasCardLine {
    pub text: String,
    pub position: [f64; 2],
    pub size: f64,
    pub centered: bool,
    pub color: [u8; 4],
}

cloud_terrastodon_registry::register_thing!(CanvasCardLine);
