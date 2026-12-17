use crate::TablePresentation;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet, Default)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PortalTabUiPatch {
    #[facet(default)]
    pub scroll_offset_x: Option<f32>,
    #[facet(default)]
    pub scroll_offset_y: Option<f32>,
    #[facet(default)]
    pub scroll_fraction_y: Option<f32>,
    #[facet(default)]
    pub table: Option<TablePresentation>,
    #[facet(default)]
    pub selected_ids: Option<Vec<String>>,
    #[facet(default)]
    pub focused_node: Option<String>,
    #[facet(default)]
    pub expanded_action_cells: Option<Vec<String>>,
}
cloud_terrastodon_registry::register_thing!(PortalTabUiPatch);
