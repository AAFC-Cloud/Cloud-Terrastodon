use super::canvas_library::CanvasLibrary;
use super::canvas_view::CanvasView;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_excalidraw::CanvasId;
use eframe::egui::Id;
use eframe::egui::Rect;
use eframe::egui::Ui;

/// The drawable area excludes the portal rails, editor tools and footer.
/// The shell selects panes before laying out their content, then resolves
/// tab drops after layout. Never reuse an older hit target for either.
#[derive(Clone, Copy)]
pub(super) struct CanvasSurface {
    pass: u64,
    pub id: CanvasId,
    pub area: Rect,
}

impl CanvasSurface {
    fn key(pane: PortalPaneId) -> Id {
        Id::new(("canvas-surface", pane))
    }

    pub fn remember(ui: &Ui, pane: PortalPaneId, id: CanvasId, area: Rect) {
        let surface = Self {
            pass: ui.ctx().cumulative_pass_nr(),
            id,
            area,
        };
        ui.data_mut(|data| data.insert_temp(Self::key(pane), surface));
    }

    fn lookup(ui: &Ui, pane: PortalPaneId) -> Option<Self> {
        ui.data(|data| data.get_temp(Self::key(pane)))
    }

    pub fn current(ui: &Ui, pane: PortalPaneId) -> Option<Self> {
        let surface = Self::lookup(ui, pane)?;
        (surface.pass == ui.ctx().cumulative_pass_nr()).then_some(surface)
    }
}

impl CanvasLibrary {
    pub(crate) fn pan_target(&self, ui: &Ui, pane: PortalPaneId, target: &PortalTabTarget) -> bool {
        let PortalTabTarget::Canvas {
            id,
            view: CanvasView::Editor,
        } = target
        else {
            return false;
        };
        let Some(surface) = CanvasSurface::lookup(ui, pane) else {
            return false;
        };
        surface.id == *id
            && surface.pass.checked_add(1) == Some(ui.ctx().cumulative_pass_nr())
            && ui.rect_contains_pointer(surface.area)
            && self.editors.get(id).is_some_and(|editor| {
                editor.gesture.is_none() && editor.dialog.is_none() && editor.conflict.is_none()
            })
    }
}
