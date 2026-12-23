use crate::PaneSemanticsSnapshot;
use crate::PortalTabUiPatch;
use crate::ScrollState;
use crate::TablePresentation;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet, Default)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PortalTabUiState {
    pub tab_id: u64,
    pub generation: u64,
    pub revision: u64,
    pub title: String,
    pub address: String,
    pub is_active: bool,
    pub scroll: ScrollState,
    pub focused_node: Option<String>,
    pub hovered_node: Option<String>,
    pub selected_ids: Vec<String>,
    pub table: TablePresentation,
    pub expanded_action_cells: Vec<String>,
    pub semantics: Option<PaneSemanticsSnapshot>,
}
cloud_terrastodon_registry::register_thing!(PortalTabUiState);
impl PortalTabUiState {
    pub fn apply(&mut self, p: PortalTabUiPatch) -> Result<()> {
        ensure!(
            p.scroll_fraction_y.is_none() || p.scroll_offset_y.is_none(),
            "choose either fraction or offset"
        );
        ensure!(
            p.scroll_fraction_y.is_none_or(|v| (0.0..=1.0).contains(&v))
                && [p.scroll_offset_x, p.scroll_offset_y]
                    .into_iter()
                    .flatten()
                    .all(|v| v.is_finite() && v >= 0.),
            "invalid scroll position"
        );
        let s = &mut self.scroll;
        if let Some(v) = p.scroll_offset_x {
            s.offset_x = v
        }
        if let Some(v) = p.scroll_offset_y {
            s.offset_y = v
        }
        if let Some(v) = p.scroll_fraction_y {
            s.offset_y = v * (s.content_height - s.viewport_height).max(0.)
        }
        if let Some(v) = p.table {
            self.table = v
        }
        if let Some(v) = p.selected_ids {
            self.selected_ids = v
        }
        if let Some(v) = p.focused_node {
            self.focused_node = Some(v)
        }
        if let Some(v) = p.expanded_action_cells {
            self.expanded_action_cells = v
        }
        self.revision += 1;
        Ok(())
    }
}
impl PortalTabUiState {
    pub fn set_expanded(&mut self, id: &str, open: bool) {
        self.expanded_action_cells.retain(|s| s != id);
        if open {
            self.expanded_action_cells.push(id.into())
        }
        self.revision += 1;
    }
}
