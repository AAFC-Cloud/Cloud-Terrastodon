use super::canvas_dialog::CanvasDialog;
use super::canvas_editor::CanvasEditor;
use super::canvas_gesture::CanvasGesture;
use super::canvas_library::CanvasLibrary;
use super::canvas_painter::CanvasPainter;
use super::canvas_result::CanvasResult;
use super::canvas_surface::CanvasSurface;
use super::canvas_textures::CanvasTextures;
use super::canvas_view::CanvasView;
use super::canvas_worker::CanvasWorker;
use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_page::PortalPage;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use crate::scope_navigation::navigation_tile;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::EventFilter;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::vec2;

/// The shell temporarily installs each visible tab while painting it. Only
/// the selected pane owns input and records the shared document's viewport.
/// An unfocused offscreen window can still size its own unique drawing.
pub(super) fn owns_editor(tabs: &PortalTabs, focused: bool) -> bool {
    let current = tabs.active_id();
    tabs.windows().iter().any(|window| window.active == current)
        && (focused
            || !tabs.windows().iter().any(|window| {
                window.active != current
                    && tabs
                        .tab(window.active)
                        .is_some_and(|tab| tab.target() == tabs.active())
            }))
}

fn navigation(app: &mut MyApp, ui: &mut Ui, target: &PortalTabTarget, pane: PortalPaneId) -> bool {
    // Keep the pane preference. A conflict restores all recovery controls.
    if let PortalTabTarget::Canvas {
        id,
        view: CanvasView::Editor,
    } = target
        && let Some(editor) = app.canvases.editors.get(id)
        && editor.zen
        && editor.conflict.is_none()
    {
        return false;
    }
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
    destination.is_some_and(|open| open.apply(app))
}

pub(crate) fn show(app: &mut MyApp, ui: &mut Ui, target: &PortalTabTarget) {
    let pane = app.tabs.active_pane();
    if navigation(app, ui, target, pane) {
        return;
    }
    let worker = CanvasWorker::new(app, ui.ctx());
    let library = &mut app.canvases;
    library.refresh_visible(ui.ctx(), target, app.background_window);
    let is_editor = matches!(
        target,
        PortalTabTarget::Canvas {
            view: CanvasView::Editor,
            ..
        }
    );
    let owns = owns_editor(&app.tabs, ui.input(|i| i.focused));
    let pending = library.job.is_some();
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
                    open = library.overview(ui, &worker, owns)
                }
                PortalTabTarget::CanvasFolders => library.folders_ui(ui, &worker),
                PortalTabTarget::Canvas { id, view } => {
                    let area = library.document(ui, &worker, id, view, owns);
                    if let Some(area) = area {
                        CanvasSurface::remember(ui, pane, id, area);
                        if let Some(link) = library
                            .editors
                            .get_mut(&id)
                            .and_then(|e| e.link_request.take())
                        {
                            open = Some(link);
                        } else if let Some(command) = library
                            .editors
                            .get_mut(&id)
                            .and_then(|e| e.file_request.take())
                        {
                            open = Some(PortalTabOpen::Current(library.file_target(id, command)));
                        }
                    }
                }
                _ => {}
            }
        });
    if !pending && library.job.is_some() {
        library.record_origin(&app.tabs);
    }
    if let Some(open) = open {
        open.apply(app);
    }
}

impl CanvasLibrary {
    pub(super) fn feedback(&mut self, ui: &mut Ui) {
        self.unseen_failure = false;
        if self.job.is_some() {
            // A pending file operation in a second pane must not resize this
            // editor and persist a different camera for the duration of the job.
            let area = ui.available_rect_before_wrap();
            let layer = eframe::egui::LayerId::new(
                eframe::egui::Order::Foreground,
                ui.id().with("canvas-file-progress"),
            );
            let paint = ui
                .ctx()
                .layer_painter(layer)
                .with_clip_rect(area.intersect(ui.clip_rect()));
            let color = ui.visuals().text_color();
            let text = paint.layout(
                "Working on local files…".to_owned(),
                eframe::egui::TextStyle::Body.resolve(ui.style()),
                color,
                (area.width() - 40.).max(1.),
            );
            let pill = eframe::egui::Align2::RIGHT_TOP.anchor_size(
                area.right_top() + vec2(-6., 6.),
                text.size() + vec2(20., 12.),
            );
            paint.rect_filled(pill, 6, ui.visuals().panel_fill);
            paint.rect_stroke(pill, 6, ui.visuals().window_stroke, StrokeKind::Inside);
            paint.galley(pill.min + vec2(10., 6.), text, color);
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
        owns: bool,
    ) -> Option<Rect> {
        self.ensure(ui.ctx(), id);
        let Some(editor) = self.editors.get_mut(&id) else {
            if let Some(e) = self.load_error.get(&id) {
                self.pending_route.take_if(|(drawing, _)| *drawing == id);
                ui.colored_label(ui.visuals().error_fg_color, e);
                if ui.button("Retry").clicked() {
                    self.load_error.remove(&id);
                }
            } else {
                ui.spinner();
            }
            return None;
        };
        if owns
            && let Some((_, request)) = self
                .pending_route
                .take_if(|(drawing, route)| *drawing == id && route.view() == view)
        {
            let was_zen = editor.zen;
            if let Err(error) = request.open(editor) {
                editor.error = Some(format!("{error:#}"));
            }
            if editor.zen != was_zen {
                // Resource navigation was laid out before the editor opened.
                ui.ctx().request_repaint();
            }
        }
        if let Some(e) = &editor.conflict {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Changes could not be saved. {e}"),
            );
            if editor.dialog.is_some() || !editor.path.is_empty() {
                ui.label(
                    "A new drawing will reopen the unfinished edit. Discarding will also clear it.",
                );
            }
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
                match format!("{} (recovered)", editor.summary.title).parse() {
                    Ok(title) => {
                        let doc = editor.doc.clone();
                        self.save_copy(worker, title, doc, Some(id));
                    }
                    Err(error) => self.error = Some(format!("{error:#}")),
                }
                return None;
            }
        }
        if let Some(error) = &editor.head.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Could not check this drawing for newer edits. {error}"),
            );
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
            CanvasView::Editor => Some(editor.draw(ui, worker, &mut self.textures, owns)),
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
                        ui.label("Export to a new file. Existing files stay intact.");
                        ui.add_space(8.);
                        editor.timeline.picker(ui, worker, &head);
                        if let Some(source) = editor.timeline.source(&head) {
                            editor
                                .export
                                .show(ui, ready, source, &mut self.textures)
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
                    self.submit_scoped(worker, "Exporting canvas", move |store, scope| {
                        store
                            .export(&snapshot, &path, options, scope)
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
        owns: bool,
    ) -> Rect {
        self.refresh_crop(textures);
        let crop_layout = self.crop.is_some();
        let editable = self.conflict.is_none();
        if !self.zen || crop_layout || !editable {
            ui.add_enabled_ui(editable, |ui| self.toolbar(ui, worker));
        }
        let interactive = owns && editable;
        let (searching, reveal) = if interactive && self.dialog.is_none() && self.find.open {
            self.find.show(ui, &self.doc, self.summary.id)
        } else {
            (false, None)
        };
        if searching {
            self.focus = !self.find.open;
        }
        let available = ui.available_size();
        let (_, area) = ui.allocate_space(vec2(available.x.max(1.), (available.y - 32.).max(1.)));
        let response = ui.interact(
            area,
            ui.make_persistent_id(("canvas-input", self.summary.id)),
            Sense::click_and_drag(),
        );
        let mut viewport = self.doc.viewport;
        viewport.size = [f64::from(area.width()), f64::from(area.height())];
        let mut surface = CanvasPainter::new(response.id, ui.painter(), area, viewport);
        let dropped = self.drop_images(ui, worker, &surface);
        if interactive {
            self.focus |= dropped;
            self.view(viewport);
            let reveal = if crop_layout {
                self.reveal_crop()
            } else {
                reveal
            };
            if let Some(action) = reveal {
                self.act(action);
                surface.view = self.doc.viewport;
            }
            if self.focus && self.dialog.is_none() {
                response.request_focus();
                self.focus = false;
            }
            if self.gesture_surface != Some(response.id) {
                self.gesture = None;
            }
            if !searching {
                self.keys(ui, &response, &surface, worker);
            }
            let held = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
            if self.file_request.is_none() && !self.handle_branch(ui, &response, held) {
                self.pointer(ui, &response, &mut surface);
            }
            if self.dialog.is_some() {
                self.gesture = None;
            } else if response.has_focus() {
                // Give the focused canvas its navigation keys. Otherwise
                // egui moves focus after a nudge and clears it before Esc
                // reaches the gesture. Tab still leaves the canvas.
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        response.id,
                        EventFilter {
                            tab: false,
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: true,
                        },
                    )
                });
            }
            self.gesture_surface = self.gesture.as_ref().map(|_| response.id);
            self.gesture_seen = self.gesture.is_some();
            surface.view = self.doc.viewport;
        } else if self.gesture_surface == Some(response.id) || !editable {
            self.gesture = None;
            self.gesture_surface = None;
        }
        if !self.pastes.is_empty() {
            self.paste_scale
                .observe(surface.view, ui.ctx().pixels_per_point());
        }
        if interactive && let Some(owner) = self.doc.selected() {
            surface.editing_text = match &self.dialog {
                Some(CanvasDialog::Text { edit: true, .. })
                    if owner.json_node.is_none() && !owner.has_json_caption() =>
                {
                    Some(owner.id.clone())
                }
                Some(CanvasDialog::Label { .. }) => self
                    .doc
                    .drawing()
                    .label_for(&owner.id)
                    .map(|label| label.id.clone()),
                _ => None,
            };
        }
        let style_preview = self
            .style_preview
            .as_ref()
            .and_then(|action| self.doc.apply(std::slice::from_ref(action)).ok());
        let images = if let Some(CanvasGesture::Branch { preview, .. }) = &self.gesture {
            // Other panes can show the same live preview at a different size.
            surface.view = preview.viewport;
            surface.view.size = viewport.size;
            surface.scene(preview, textures, None)
        } else {
            surface.scene(
                style_preview.as_ref().unwrap_or(&self.doc),
                textures,
                self.gesture.as_ref(),
            )
        };
        if !self.pastes.is_empty() {
            textures.note_pending_pastes(&self.doc, self.pastes.len());
        }
        for paste in &mut self.pastes {
            paste.paint(&surface, textures);
        }
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| interactive && area.contains(*p));
        if interactive && self.dialog.is_none() {
            self.find.highlight(&surface);
        }
        if self.crop.is_some() {
            self.crop_overlay(&surface, textures);
        } else {
            self.overlay(&surface, pointer);
        }
        ui.painter().rect_stroke(
            area,
            2,
            Stroke::new(1., Color32::from_black_alpha(32)),
            StrokeKind::Inside,
        );
        self.footer(ui, &images, textures);
        if interactive {
            self.style_window(ui, area);
            if !self.inline_text(ui, &surface) {
                self.dialog_ui(ui, worker);
            }
        }
        if interactive || dropped {
            self.finish(worker);
        }
        area
    }
}
