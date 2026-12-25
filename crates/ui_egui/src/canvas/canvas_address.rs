use super::CanvasLibrary;
use super::CanvasView;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasId;
use std::path::PathBuf;

/// The current request shown in the address bar. Keep user-entered paths
/// out of persisted tab routes and only format the CLI when inputs change.
#[derive(Clone, Debug, PartialEq)]
pub enum CanvasAddress {
    List,
    Folders,
    Discover,
    Show {
        id: CanvasId,
        revision: Option<u64>,
    },
    History(CanvasId),
    Export {
        id: CanvasId,
        revision: u64,
        path: PathBuf,
        options: CanvasExportOptions,
    },
}

impl CanvasLibrary {
    pub(crate) fn address(&self, target: &PortalTabTarget) -> Option<CanvasAddress> {
        let (id, view) = match *target {
            PortalTabTarget::Page(PortalPage::Excalidraw) => return Some(CanvasAddress::List),
            PortalTabTarget::CanvasFolders => {
                return Some(if self.discovery.is_some() {
                    CanvasAddress::Discover
                } else {
                    CanvasAddress::Folders
                });
            }
            PortalTabTarget::Canvas { id, view } => (id, view),
            _ => return None,
        };
        if view == CanvasView::Editor {
            return Some(CanvasAddress::Show { id, revision: None });
        }
        let editor = self.editors.get(&id);
        let revision = editor.and_then(|e| e.timeline.selected_revision());
        if view == CanvasView::History && revision.is_none() {
            return Some(CanvasAddress::History(id));
        }
        if view == CanvasView::Export
            && let Some(editor) = editor
            && editor.clean()
            && let Some((path, options)) = editor.export.request()
        {
            return Some(CanvasAddress::Export {
                id,
                revision: revision.unwrap_or(editor.summary.revision.number),
                path,
                options,
            });
        }
        Some(CanvasAddress::Show { id, revision })
    }
}
