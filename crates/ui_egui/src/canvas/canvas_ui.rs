use super::canvas_editor::CanvasEditor;
use super::canvas_library::CanvasLibrary;
use super::canvas_painter::CanvasPainter;
use super::canvas_result::CanvasResult;
use super::canvas_textures::CanvasTextures;
use super::canvas_view::CanvasView;
use super::canvas_worker::CanvasWorker;
use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use crate::scope_navigation::navigation_tile;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::vec2;

pub(crate) fn show(app: &mut MyApp, ui: &mut Ui, target: &PortalTabTarget) {
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let destination = sidebar.show_resource(
        ui,
        "Excalidraw navigation",
        154.,
        Frame::NONE,
        |ui, expanded| {
            let mut open = None;
            let mut tile = |title: &str, page: PortalPage, route: PortalTabTarget| {
                if let Some(link) = navigation_tile(
                    ui,
                    title,
                    page_icon(page),
                    *target == route,
                    expanded,
                    || route,
                ) {
                    open = Some(link);
                }
            };
            if let PortalTabTarget::Canvas { id, .. } = target {
                for (view, page) in [
                    (CanvasView::Editor, PortalPage::Excalidraw),
                    (CanvasView::Export, PortalPage::SelectedItems),
                    (CanvasView::History, PortalPage::History),
                ] {
                    tile(view.label(), page, view.target(*id));
                }
            } else {
                tile(
                    "Overview",
                    PortalPage::Excalidraw,
                    PortalTabTarget::Page(PortalPage::Excalidraw),
                );
                tile(
                    "Folders",
                    PortalPage::WorkDirs,
                    PortalTabTarget::CanvasFolders,
                );
            }
            open
        },
    );
    app.tabs.set_pane_resource_navigation(pane, sidebar);
    if destination.is_some_and(|open| open.apply(app)) {
        return;
    }
    let worker = CanvasWorker::new(app, ui.ctx());
    let library = &mut app.canvases;
    library.refresh_visible(ui.ctx());
    let is_editor = matches!(
        target,
        PortalTabTarget::Canvas {
            view: CanvasView::Editor,
            ..
        }
    );
    let margin = if is_editor {
        Margin::symmetric(5, 3)
    } else {
        Margin::symmetric(18, 14)
    };
    let mut open = None;
    CentralPanel::default()
        .frame(Frame::NONE.inner_margin(margin))
        .show(ui, |ui| {
            library.feedback(ui);
            match *target {
                PortalTabTarget::Page(PortalPage::Excalidraw) => {
                    open = library.overview(ui, &worker)
                }
                PortalTabTarget::CanvasFolders => library.folders_ui(ui, &worker),
                PortalTabTarget::Canvas { id, view } => {
                    let area = library.document(ui, &worker, id, view);
                    if let Some(area) = area {
                        super::canvas_tab_drop::mark_surface(ui, pane, id, area);
                    }
                }
                _ => {}
            }
        });
    if let Some(open) = open {
        open.apply(app);
    }
}

impl CanvasLibrary {
    pub(super) fn feedback(&mut self, ui: &mut Ui) {
        self.unseen_failure = false;
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Working on local files…");
            });
        }
        for (message, color) in [
            (&mut self.error, ui.visuals().error_fg_color),
            (&mut self.message, ui.visuals().text_color()),
        ] {
            if let Some(value) = message.as_deref() {
                let mut close = false;
                ui.horizontal_top(|ui| {
                    close = ui.small_button("Dismiss").clicked();
                    ui.colored_label(color, value);
                });
                if close {
                    *message = None;
                }
            }
        }
    }

    fn document(
        &mut self,
        ui: &mut Ui,
        worker: &CanvasWorker,
        id: CanvasId,
        view: CanvasView,
    ) -> Option<Rect> {
        self.ensure(ui.ctx(), id);
        let Some(editor) = self.editors.get_mut(&id) else {
            if let Some(e) = self.load_error.get(&id) {
                ui.colored_label(ui.visuals().error_fg_color, e);
                if ui.button("Retry").clicked() {
                    self.load_error.remove(&id);
                }
            } else {
                ui.spinner();
            }
            return None;
        };
        if let Some(e) = &editor.conflict {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Changes could not be saved. {e}"),
            );
            let save_copy = ui
                .add_enabled(
                    self.job.is_none(),
                    Button::new("Keep these changes in a new drawing"),
                )
                .clicked();
            let reload = ui
                .add_enabled(
                    self.job.is_none(),
                    Button::new("Discard unsaved changes and reload"),
                )
                .clicked();
            if reload {
                self.editors.remove(&id);
                return None;
            }
            if save_copy {
                let doc = editor.doc.clone();
                let title = format!("{} (recovered)", editor.summary.title);
                self.save_copy(worker, title, doc, Some(id));
                return None;
            }
        }
        editor.show_notice(ui);
        if !editor.summary.warnings.is_empty() {
            ui.collapsing(
                format!("{} compatibility notes", editor.summary.warnings.len()),
                |ui| {
                    ScrollArea::vertical().max_height(80.).show(ui, |ui| {
                        for warning in &editor.summary.warnings {
                            ui.label(warning);
                        }
                    });
                },
            );
        }
        match view {
            CanvasView::Editor => Some(editor.draw(ui, worker, &mut self.textures)),
            CanvasView::Export | CanvasView::History => {
                let ready = self.job.is_none() && editor.clean();
                let head = CanvasSnapshot {
                    document: editor.doc.clone(),
                    summary: editor.summary.clone(),
                };
                editor.timeline.poll(ui, worker, id);
                if !ready {
                    if editor.dialog.is_some()
                        || editor.gesture.is_some()
                        || !editor.path.is_empty()
                    {
                        ui.label("Finish or cancel the current gesture in Editor first.");
                    } else if editor.conflict.is_none() && self.job.is_none() {
                        ui.label("Finishing the latest changes…");
                    }
                }
                if view == CanvasView::History {
                    if let Some(action) =
                        editor
                            .timeline
                            .show(ui, worker, &head, &mut self.textures, ready)
                    {
                        editor.history_action(action);
                        editor.finish(worker);
                    }
                    return None;
                }
                let mut copy = None;
                let export = ScrollArea::vertical()
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.heading("Export drawing");
                            if let Some(source) = editor.timeline.source(&head) {
                                ui.add_space(10.);
                                copy = editor
                                    .export
                                    .copy_menu(ui, ready, source)
                                    .map(|name| (name, source.document.clone()));
                            }
                        });
                        ui.label("Create a new local file. Existing files are never replaced.");
                        ui.add_space(12.);
                        editor.timeline.picker(ui, worker, &head);
                        if let Some(source) = editor.timeline.source(&head) {
                            editor
                                .export
                                .show(
                                    ui,
                                    ready,
                                    source,
                                    &worker.store.assets(),
                                    &mut self.textures,
                                )
                                .map(|(path, options)| (path, options, source.clone()))
                        } else {
                            ui.spinner();
                            None
                        }
                    })
                    .inner;
                if let Some((title, doc)) = copy {
                    self.save_copy(worker, title, doc, None);
                } else if let Some((path, options, snapshot)) = export {
                    self.submit(worker, "Exporting canvas", move |store| {
                        store
                            .export_with(&snapshot, &path, options)
                            .map(CanvasResult::Exported)
                    });
                }
                None
            }
        }
    }
}

impl CanvasEditor {
    pub(super) fn show_notice(&mut self, ui: &mut Ui) {
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
            if ui.small_button("Dismiss").clicked() {
                self.error = None;
            }
        }
        self.unseen_failure = false;
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        worker: &CanvasWorker,
        textures: &mut CanvasTextures,
    ) -> Rect {
        self.toolbar(ui, worker);
        let available = ui.available_size();
        let (_, area) = ui.allocate_space(vec2(available.x.max(1.), (available.y - 32.).max(1.)));
        let response = ui.interact(
            area,
            ui.make_persistent_id(("canvas-input", self.summary.id)),
            Sense::click_and_drag(),
        );
        let mut viewport = self.doc.viewport;
        viewport.size = [f64::from(area.width()), f64::from(area.height())];
        self.view(viewport);
        let mut surface = CanvasPainter::new(ui.painter(), area, self.doc.viewport);
        if self.focus && self.dialog.is_none() {
            response.request_focus();
            self.focus = false;
        }
        self.drop_images(ui, worker, &surface);
        self.keys(ui, &response, &surface, worker);
        self.pointer(ui, &response, &surface);
        surface.view = self.doc.viewport;
        surface.scene(
            &self.doc,
            &worker.store.assets(),
            textures,
            self.gesture.as_ref(),
        );
        for paste in &mut self.pastes {
            paste.paint(&surface, textures);
        }
        self.overlay(&surface, ui.input(|i| i.pointer.hover_pos()));
        ui.painter().rect_stroke(
            area,
            2,
            Stroke::new(1., Color32::from_black_alpha(32)),
            StrokeKind::Inside,
        );
        self.footer(ui);
        self.dialog_ui(ui, worker);
        self.finish(worker);
        area
    }
}
