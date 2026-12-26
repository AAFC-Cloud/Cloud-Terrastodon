use super::CanvasLibrary;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_excalidraw::CanvasId;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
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

impl CanvasLibrary {
    pub(crate) fn window_route(&mut self, route: &str) -> Result<PortalTabTarget> {
        self.pending_find = None;
        if route == "folders" {
            return Ok(PortalTabTarget::CanvasFolders);
        }
        let (id, section) = route.split_once('/').unwrap_or((route, ""));
        let id = id.parse()?;
        if let ("find", query) = section.split_once('/').unwrap_or((section, "")) {
            ensure!(
                !query
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')),
                "Use a single line for a canvas search"
            );
            if let Some(editor) = self.editors.get(&id) {
                ensure!(
                    editor.can_start_input(),
                    "Finish the current canvas action before searching"
                );
            }
            self.pending_find = Some((id, query.trim().to_owned()));
            return Ok(CanvasView::Editor.target(id));
        }
        let view = match section {
            "" | "editor" => CanvasView::Editor,
            "history" => CanvasView::History,
            "export" => CanvasView::Export,
            _ => {
                bail!("Unknown canvas view {section}");
            }
        };
        Ok(view.target(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_page::PortalPage;
    use cloud_terrastodon_excalidraw::CanvasStore;

    #[test]
    fn window_routes_open_managed_drawings_only() -> Result<()> {
        let id = CanvasId::new();
        let temp = tempfile::tempdir()?;
        let mut library = CanvasLibrary::new(CanvasStore::new(temp.path().to_owned()));
        for view in [CanvasView::Editor, CanvasView::Export, CanvasView::History] {
            let target = library.window_route(&format!("{id}/{}", view.label().to_lowercase()))?;
            assert_eq!(target, view.target(id));
            assert_eq!(target.page(), PortalPage::Excalidraw);
            let restored: PortalTabTarget = facet_json::from_str(&facet_json::to_string(&target)?)?;
            assert_eq!(restored, target);
        }
        let query = "Review design/Plan";
        let target = library.window_route(&format!("{id}/find/{query}"))?;
        assert_eq!(target, CanvasView::Editor.target(id));
        assert!(!facet_json::to_string(&target)?.contains(query));
        assert_eq!(library.pending_find, Some((id, query.into())));
        library.window_route("folders")?;
        assert!(library.pending_find.is_none());
        assert!(library.window_route("../not-a-document").is_err());
        assert!(library.window_route(&format!("{id}/open.exe")).is_err());
        assert!(
            library
                .window_route(&format!("{id}/find/bad\nquery"))
                .is_err()
        );
        assert!(library.pending_find.is_none());
        Ok(())
    }
}
