use super::canvas_library::CanvasLibrary;
use super::canvas_painter::ACCENT;
use super::canvas_worker::CanvasWorker;
use crate::app::MyApp;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_ui_shell::portal_pane_id::PortalPaneId;
use cloud_terrastodon_ui_shell::portal_tab_drag::PortalTabDrag;
use cloud_terrastodon_ui_shell::portal_tab_id::PortalTabId;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::DragAndDrop;
use eframe::egui::FontId;
use eframe::egui::Id;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use eyre::eyre;

/// A preview has no actions. A release consumes the payload but never
/// removes, activates or reparents the original tabs.
struct CanvasTabDrop {
    id: CanvasId,
    actions: Vec<CanvasAction>,
}

pub(super) fn mark_surface(ui: &Ui, pane: PortalPaneId, id: CanvasId, area: Rect) {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|data| data.insert_temp(Id::new(("canvas-surface", pane)), (pass, id, area)));
}

impl CanvasTabDrop {
    fn claim(
        ui: &Ui,
        pane: PortalPaneId,
        pointer: Pos2,
        library: &CanvasLibrary,
        tabs: &PortalTabs,
        address: impl Fn(PortalTabId) -> Option<String>,
    ) -> Result<Option<Self>> {
        let Some(payload) = DragAndDrop::payload::<PortalTabDrag>(ui.ctx()) else {
            return Ok(None);
        };
        let Some((pass, id, area)) = ui
            .data(|data| data.get_temp::<(u64, CanvasId, Rect)>(Id::new(("canvas-surface", pane))))
        else {
            return Ok(None);
        };
        if pass != ui.ctx().cumulative_pass_nr()
            || !area.contains(pointer)
            || payload.tab_id().is_none()
        {
            return Ok(None);
        }
        let Some(editor) = library.editors.get(&id) else {
            return Ok(None);
        };
        let dest = pointer - area.min;
        let mut view = editor.doc.viewport;
        view.size = [f64::from(area.width()), f64::from(area.height())];
        let center = view.world([f64::from(dest.x), f64::from(dest.y)]);
        let released = ui.input(|i| i.pointer.button_released(PointerButton::Primary));
        let paint = ui.painter().with_clip_rect(area);
        paint.rect_stroke(area, 4, Stroke::new(2., ACCENT), StrokeKind::Inside);
        let pill = Rect::from_center_size(area.center_top() + vec2(0., 30.), vec2(238., 34.));
        paint.rect_filled(pill, 7, ACCENT);
        paint.text(
            pill.center(),
            Align2::CENTER_CENTER,
            "Drop a reference · keep tab open",
            FontId::proportional(13.),
            Color32::WHITE,
        );

        let mut actions = Vec::new();
        if released {
            DragAndDrop::take_payload::<PortalTabDrag>(ui.ctx());
            for tab in payload.tabs(tabs) {
                let address =
                    address(tab).ok_or_else(|| eyre!("This tab has no address to insert."))?;
                let at = [center[0], center[1] + actions.len() as f64 * 32.];
                actions.push(CanvasAction::Reference { at, address });
            }
        }
        Ok(Some(Self { id, actions }))
    }
}

/// A drag outside a live canvas is left to the shell's normal pane split logic.
pub(crate) fn tab_drop(app: &mut MyApp, ui: &Ui, pane: PortalPaneId, pointer: Pos2) -> bool {
    let drop = match CanvasTabDrop::claim(ui, pane, pointer, &app.canvases, &app.tabs, |tab| {
        app.canvas_tab_address(ui, tab)
    }) {
        Ok(None) => return false,
        Err(e) => {
            app.canvases.error = Some(format!("{e:#}"));
            return true;
        }
        Ok(Some(drop)) => drop,
    };
    if drop.actions.is_empty() {
        return true;
    }
    let worker = CanvasWorker::new(app, ui.ctx());
    if let Some(editor) = app.canvases.editors.get_mut(&drop.id) {
        if editor.busy
            || editor.conflict.is_some()
            || editor.dialog.is_some()
            || editor.gesture.is_some()
            || !editor.path.is_empty()
        {
            editor.error = Some("Finish the previous edit before dropping a tab.".into());
        } else {
            editor.actions(&drop.actions);
            editor.finish(&worker);
        }
    }
    ui.ctx().request_repaint();
    true
}

#[cfg(test)]
mod tests {
    use super::super::canvas_editor::CanvasEditor;
    use super::super::canvas_view::CanvasView;
    use super::*;
    use crate::portal_page::PortalPage;
    use crate::portal_tab_target::PortalTabTarget;
    use cloud_terrastodon_excalidraw::CanvasScene;
    use cloud_terrastodon_excalidraw::CanvasStore;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::RawInput;
    use eframe::egui::pos2;

    #[test]
    fn live_surface_accepts_one_inert_reference_without_moving_the_tab() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut library = CanvasLibrary::new(CanvasStore::new(dir.path().to_owned()));
        let snapshot = library
            .store
            .create("Destination".into(), None, CanvasScene::blank()?)?;
        let id = snapshot.summary.id;
        let mut editor = CanvasEditor::new(snapshot);
        editor.doc.viewport.zoom = 2.;
        editor.doc.viewport.center = [8., 12.];
        // A second pane may be a different size than the saved viewport.
        editor.doc.viewport.size = [1240., 720.];
        library.editors.insert(id, editor);
        let mut tabs = PortalTabs::default();
        let target = CanvasView::Editor.target(id);
        tabs.open(target.clone());
        let source = PortalTabTarget::Page(PortalPage::Excalidraw);
        let tab = tabs.open_background(source.clone());
        let pane = tabs.active_pane();
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(100., 100.), vec2(800., 600.));
        let pos = area.center() + vec2(64., -40.);
        let address = "ct excalidraw list";
        let resolve = |t| (t == tab).then(|| address.to_owned());
        for pressed in [true, false] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.))),
                events: vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                if pressed {
                    DragAndDrop::set_payload(&ctx, PortalTabDrag::Tab(tab));
                }
                // A stale rectangle from a previous frame must not claim the drop.
                assert!(
                    CanvasTabDrop::claim(ui, pane, pos, &library, &tabs, resolve)
                        .unwrap()
                        .is_none()
                );
                mark_surface(ui, pane, id, area);
                assert!(
                    CanvasTabDrop::claim(ui, pane, Pos2::ZERO, &library, &tabs, resolve)
                        .unwrap()
                        .is_none()
                );
                let drop = CanvasTabDrop::claim(ui, pane, pos, &library, &tabs, resolve)
                    .unwrap()
                    .unwrap();
                assert_eq!(drop.id, id);
                assert_eq!(drop.actions.len(), usize::from(!pressed));
                assert_eq!(
                    DragAndDrop::has_payload_of_type::<PortalTabDrag>(&ctx),
                    pressed
                );
                if !pressed {
                    library.editors.get_mut(&id).unwrap().actions(&drop.actions);
                }
            });
            output.textures_delta.clear();
        }
        let item = library.editors[&id].doc.selected().unwrap();
        assert_eq!(item.reference.as_deref(), Some(address));
        assert_eq!([item.bounds.x, item.bounds.y], [40., -8.]);
        assert_eq!(tabs.tab(tab).unwrap().target(), &source);
        assert_eq!(tabs.active(), &target);
        assert_eq!(tabs.active_pane(), pane);
        Ok(())
    }
}
