use super::CanvasIconKey;
use facet::Facet;

/// Saved appearance of a CT reference. An empty title or absent icon uses
/// the destination's default. Only the separate address controls navigation.
#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
pub struct CanvasCardPresentation {
    #[facet(default)]
    pub title: String,
    #[facet(default)]
    pub subtitle: String,
    pub icon: Option<CanvasIconKey>,
}

cloud_terrastodon_registry::register_thing!(CanvasCardPresentation);
