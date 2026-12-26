use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_excalidraw::CanvasId;
use facet::Facet;

/// Destination within an open drawing. Addresses never contain user file paths.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum CanvasView {
    Editor,
    Export,
    History,
}

impl CanvasView {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Editor => "Editor",
            Self::Export => "Export",
            Self::History => "History",
        }
    }

    pub(crate) fn target(self, id: CanvasId) -> PortalTabTarget {
        PortalTabTarget::Canvas { id, view: self }
    }
}
