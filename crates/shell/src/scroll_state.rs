use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet, Default)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ScrollState {
    pub content_width: f32,
    pub content_height: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}
cloud_terrastodon_registry::register_thing!(ScrollState);
