use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_excalidraw::CanvasId;
use eyre::Result;
use eyre::bail;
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

    pub(crate) fn route(route: &str) -> Result<PortalTabTarget> {
        if route == "folders" {
            return Ok(PortalTabTarget::CanvasFolders);
        }
        let (id, section) = route.split_once('/').unwrap_or((route, ""));
        let view = match section {
            "" | "editor" => Self::Editor,
            "history" => Self::History,
            "export" => Self::Export,
            _ => {
                bail!("Unknown canvas view {section}");
            }
        };
        Ok(view.target(id.parse()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_page::PortalPage;

    #[test]
    fn window_routes_open_managed_drawings_only() -> Result<()> {
        let id = CanvasId::new();
        for view in [CanvasView::Editor, CanvasView::Export, CanvasView::History] {
            let target = CanvasView::route(&format!("{id}/{}", view.label().to_lowercase()))?;
            assert_eq!(target, view.target(id));
            assert_eq!(target.page(), PortalPage::Excalidraw);
            let restored: PortalTabTarget = facet_json::from_str(&facet_json::to_string(&target)?)?;
            assert_eq!(restored, target);
        }
        assert!(CanvasView::route("../not-a-document").is_err());
        assert!(CanvasView::route(&format!("{id}/open.exe")).is_err());
        Ok(())
    }
}
