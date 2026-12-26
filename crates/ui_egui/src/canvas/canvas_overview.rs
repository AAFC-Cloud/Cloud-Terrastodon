use super::canvas_file_command::CanvasFileCommand;
use super::canvas_library::CanvasLibrary;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_painter::zoom_label;
use super::canvas_result::CanvasResult;
use super::canvas_shortcut::CanvasShortcut;
use super::canvas_view::CanvasView;
use super::canvas_worker::CanvasWorker;
use crate::format_timestamp::format_timestamp;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_excalidraw::CanvasFormat;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasTitle;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;
use eframe::egui::vec2;
use egui_extras::Column;
use egui_extras::TableBuilder;
use std::path::PathBuf;

impl CanvasLibrary {
    pub(super) fn overview(
        &mut self,
        ui: &mut Ui,
        worker: &CanvasWorker,
        owns: bool,
    ) -> Option<PortalTabOpen> {
        let import_id = ui.make_persistent_id("canvas-import-path");
        if owns {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    if let Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        ..
                    } = event
                        && CanvasFileCommand::pressed(*key, *modifiers)
                            == Some(CanvasFileCommand::Open)
                    {
                        self.focus_import = true;
                        false
                    } else {
                        true
                    }
                })
            });
            if std::mem::take(&mut self.focus_import) {
                let mut state = TextEdit::load_state(ui.ctx(), import_id).unwrap_or_default();
                state.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(0),
                    CCursor::new(self.import_path.chars().count()),
                )));
                state.store(ui.ctx(), import_id);
                ui.memory_mut(|memory| memory.request_focus(import_id));
            }
        }
        self.drop_drawing(ui, worker);
        ui.horizontal(|ui| {
            ui.add(
                Image::new(crate::icons::page_icon(
                    crate::portal_page::PortalPage::Excalidraw,
                ))
                .fit_to_exact_size(vec2(32., 32.)),
            );
            ui.label(RichText::new("Excalidraw").strong().size(24.));
        });
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.name)
                    .hint_text("Untitled canvas")
                    .desired_width(185.),
            );
            let button = Button::new(
                RichText::new("+  New canvas")
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(ACCENT)
            .corner_radius(5.);
            if (ui.add_enabled(self.job.is_none(), button).clicked()
                || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                && self.job.is_none()
            {
                match CanvasTitle::with_fallback(&self.name, "Untitled canvas") {
                    Ok(name) => self.submit(worker, "Creating canvas", move |store| {
                        Ok(CanvasResult::Opened(Box::new(store.create(
                            name,
                            None,
                            CanvasScene::blank()?,
                        )?)))
                    }),
                    Err(error) => self.error = Some(format!("{error:#}")),
                }
            }
            ui.add_space(6.);
            let field = ui
                .add(
                    TextEdit::singleline(&mut self.import_path)
                        .id(import_id)
                        .hint_text("Local drawing path")
                        .desired_width((ui.available_width() - 95.).clamp(155., 330.)),
                )
                .on_hover_text(format!(
                    "Open a drawing  ·  {}\nPaste a local path and press Enter to import a copy.",
                    CanvasShortcut::command_key(Key::O)
                ));
            if !self.import_path.trim().is_empty() {
                if ui
                    .add_enabled(self.job.is_none(), Button::new("Import"))
                    .clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                {
                    self.import(worker, from_field(&self.import_path), false);
                }
                let path = from_field(&self.import_path);
                if CanvasFormat::for_path(&path) == Some(CanvasFormat::JsonCanvas)
                    && import_images_button(ui, self.job.is_none())
                {
                    self.import(worker, path, true);
                }
            } else {
                ui.add_enabled(false, Button::new("Import"));
            }
        });
        ui.add_space(6.);
        ui.weak("Drop a .canvas, .excalidraw or scene JSON here, or enter its path. PNG and SVG need an embedded scene.");
        if let Some(error) = &self.inventory.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Could not refresh recent drawings. {error}"),
            );
        }
        if !self.read_errors.is_empty() {
            ui.add_space(8.);
            let message = if self.read_errors.len() == 1 {
                "One drawing could not be listed".to_owned()
            } else {
                format!("{} problems reading drawings", self.read_errors.len())
            };
            ui.collapsing(
                RichText::new(message).color(ui.visuals().error_fg_color),
                |ui| {
                    ScrollArea::vertical()
                        .id_salt("drawing-read-errors")
                        .max_height(ui.available_height() * 0.3)
                        .show(ui, |ui| {
                            for problem in &self.read_errors {
                                ui.label(problem);
                            }
                        });
                },
            );
        }
        ui.add_space(18.);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Recently edited").size(18.).strong());
            ui.weak(self.rows.len().to_string());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text("Filter by title")
                        .desired_width(172.),
                );
            });
        });
        ui.add_space(6.);
        if self.rows.is_empty() {
            if self.inventory.error.is_some() || !self.read_errors.is_empty() {
                return None;
            }
            if self.inventory.pending() {
                ui.spinner();
                return None;
            }
            Frame::group(ui.style()).show(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.add_space(10.);
                ui.strong("Create your first drawing");
                ui.label("Choose New canvas, import a local drawing, or add a discovery root in Folders.");
                ui.add_space(10.);
            });
            return None;
        }
        let filter = self.search.trim().to_lowercase();
        // Keep the normal virtualized view proportional to visible rows.
        // A filter needs indices only, never a second search for each hit.
        let matches = (!filter.is_empty()).then(|| {
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(index, row)| {
                    row.title
                        .as_str()
                        .to_lowercase()
                        .contains(&filter)
                        .then_some(index)
                })
                .collect::<Vec<_>>()
        });
        let count = matches.as_ref().map_or(self.rows.len(), Vec::len);
        if count == 0 {
            ui.weak("No drawings match this title.");
            return None;
        }
        let mut open = None;
        let mut targets = Vec::new();
        ui.style_mut().interaction.selectable_labels = false;
        let wide = ui.available_width() > 635.;
        let thumb = if wide { 156. } else { 105. };
        let mut table = TableBuilder::new(ui)
            .striped(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(thumb))
            .column(Column::remainder().at_least(104.).clip(true));
        if wide {
            table = table
                .column(Column::exact(105.))
                .column(Column::exact(164.));
        }
        table
            .header(28., |mut header| {
                for name in ["Last view", "Drawing", "Elements", "Edited"]
                    .into_iter()
                    .take(if wide { 4 } else { 2 })
                {
                    header.col(|ui| {
                        ui.strong(name);
                    });
                }
            })
            .body(|body| {
                body.rows(if wide { 99. } else { 76. }, count, |mut row| {
                    let index = matches
                        .as_ref()
                        .map_or(row.index(), |rows| rows[row.index()]);
                    let id = self.rows[index].id;
                    let mut thumbnail = Rect::NOTHING;
                    row.col(|ui| {
                        thumbnail = ui.max_rect().intersect(ui.clip_rect());
                        self.thumbnail(ui, id)
                    });
                    let mut area = thumbnail;
                    let entry = &self.rows[index];
                    let view = self
                        .editors
                        .get(&id)
                        .map_or(entry.viewport, |editor| editor.doc.viewport);
                    let zoom = zoom_label(view.zoom);
                    let time = format_timestamp(entry.revision.saved_at);
                    row.col(|ui| {
                        area = area.union(ui.max_rect().intersect(ui.clip_rect()));
                        ui.vertical(|ui| {
                            ui.add_space(if wide { 24. } else { 7. });
                            ui.add(
                                Label::new(RichText::new(entry.title.as_str()).strong().size(15.))
                                    .truncate(),
                            );
                            let details = if wide {
                                format!(
                                    "{zoom}  ·  r{}  ·  {}",
                                    entry.revision.number, entry.revision.change
                                )
                            } else {
                                let unit = if entry.elements == 1 { "item" } else { "items" };
                                format!("{zoom}  ·  {} {unit}", entry.elements)
                            };
                            ui.add(Label::new(RichText::new(details).weak().small()).truncate());
                            if !wide {
                                ui.add(Label::new(RichText::new(&time).weak().small()).truncate());
                            }
                        });
                    });
                    if wide {
                        row.col(|ui| {
                            ui.label(entry.elements.to_string());
                        });
                        row.col(|ui| {
                            area = area.union(ui.max_rect().intersect(ui.clip_rect()));
                            ui.label(time);
                        });
                    }
                    if area.is_positive() {
                        targets.push((id, area, thumbnail));
                    }
                });
            });
        // A TableRow's response is the union of all its cells but keeps the
        // first cell's ID. Use a separate, stable hit target for the whole
        // visible row so the portal can add drag and context-menu semantics.
        for (id, area, thumbnail) in targets {
            let response = ui
                .interact(
                    area,
                    ui.make_persistent_id(("canvas-row", id)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
            if response.hovered() {
                ui.painter()
                    .rect_filled(area, 3, ACCENT.gamma_multiply(0.10));
            }
            if let Some(request) =
                PortalTabOpen::from_navigation_response(&response, || CanvasView::Editor.target(id))
            {
                open = Some(request);
            } else if response.hover_pos().is_some_and(|p| thumbnail.contains(p))
                && let Some(editor) = self.editors.get(&id)
            {
                response.on_hover_ui_at_pointer(|ui| {
                    let view = editor.doc.viewport;
                    let max = vec2(404., 266.).min(ui.ctx().content_rect().size() * 0.65);
                    let [w, h] = view.preview([f64::from(max.x), f64::from(max.y)]).size;
                    let (frame, _) =
                        ui.allocate_exact_size(vec2(w as f32, h as f32), Sense::hover());
                    CanvasPainter::preview(
                        ui.make_persistent_id(("canvas-detail", id)),
                        ui.painter(),
                        frame,
                        view,
                        &editor.doc,
                        &mut self.textures,
                        None,
                    );
                    ui.weak(format!("Last view at {}", zoom_label(view.zoom)));
                });
            }
        }
        open
    }

    fn thumbnail(&mut self, ui: &mut Ui, id: CanvasId) {
        self.ensure(ui.ctx(), id);
        let frame = ui.max_rect().shrink(5.);
        let Some(editor) = self.editors.get(&id) else {
            if self.load_error.contains_key(&id) {
                ui.weak("Unavailable");
            } else {
                ui.spinner();
            }
            return;
        };
        CanvasPainter::preview(
            ui.make_persistent_id(("canvas-thumbnail", id)),
            ui.painter(),
            frame,
            editor.doc.viewport,
            &editor.doc,
            &mut self.textures,
            None,
        );
    }

    pub(super) fn import(&mut self, worker: &CanvasWorker, path: PathBuf, with_assets: bool) {
        self.submit_scoped(worker, "Importing canvas", move |store, scope| {
            let snapshot = if with_assets {
                store.import_with_assets(&path, scope)?
            } else {
                store.import_scoped(&path, scope)?
            };
            Ok(CanvasResult::Opened(Box::new(snapshot)))
        });
    }

    pub(super) fn folders_ui(&mut self, ui: &mut Ui, worker: &CanvasWorker) {
        self.drop_folder(ui);
        ui.label(RichText::new("Folders").strong().size(23.));
        if let Some(error) = &self.roots.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Could not read discovery folders. {error}"),
            );
        }
        ui.label("Search only folders you choose, including their subfolders. Removing a folder leaves its files untouched.");
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            let field = ui.add(
                TextEdit::singleline(&mut self.folder_path)
                    .desired_width((ui.available_width() - 215.).clamp(180., 500.))
                    .hint_text("Drop a folder or enter a path"),
            );
            let valid = self.job.is_none()
                && self.scanning.is_none()
                && !self.folder_path.trim().is_empty();
            if ui.add_enabled(valid, Button::new("Add folder")).clicked()
                || (valid && field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                let path = from_field(&self.folder_path);
                self.submit(worker, "Adding canvas folder", move |store| {
                    store
                        .configure_folder(&path, true)
                        .map(CanvasResult::Folders)
                });
            }
            if ui
                .add_enabled(
                    !self.folders.is_empty() && self.scanning.is_none() && self.job.is_none(),
                    Button::new("Scan folders"),
                )
                .clicked()
            {
                self.scan(worker);
            }
        });
        if self.folders.is_empty() {
            ui.add_space(18.);
            if self.roots.pending() {
                ui.spinner();
            } else if self.roots.error.is_none() {
                ui.weak("No discovery folders configured.");
            }
            return;
        }
        let mut remove = None;
        ScrollArea::vertical()
            .id_salt("roots")
            .max_height(150.)
            .show(ui, |ui| {
                for root in &self.folders {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                self.job.is_none() && self.scanning.is_none(),
                                Button::new("Remove"),
                            )
                            .clicked()
                        {
                            remove = Some(root.clone());
                        }
                        ui.add(Label::new(root.display().to_string()).truncate());
                    });
                }
            });
        if let Some(root) = remove {
            self.submit(worker, "Removing canvas folder", move |store| {
                store
                    .configure_folder(&root, false)
                    .map(CanvasResult::Folders)
            });
        }
        ui.add_space(12.);
        ui.label(RichText::new("Discovered drawings").size(18.).strong());
        if self.scanning.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Checking drawing metadata…");
            });
            return;
        }
        let Some(data) = &self.discovery else {
            ui.weak("Choose Scan folders to look for editable drawings.");
            return;
        };
        if data.skipped_online_only > 0 {
            ui.weak(format!("Skipped {} online-only files or folders. Make them available locally to include them.", data.skipped_online_only));
        }
        if !data.errors.is_empty() {
            ui.collapsing(
                format!(
                    "{} files or directories could not be read",
                    data.errors.len()
                ),
                |ui| {
                    ScrollArea::vertical().max_height(120.).show(ui, |ui| {
                        for e in &data.errors {
                            ui.label(e);
                        }
                    });
                },
            );
        }
        if data.files.is_empty() {
            ui.weak("No editable drawings found.");
            return;
        }
        let mut import = None;
        ScrollArea::vertical().id_salt("discovered").show_rows(
            ui,
            48.,
            data.files.len(),
            |ui, range| {
                for item in &data.files[range] {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            if ui
                                .add_enabled(self.job.is_none(), Button::new("Import copy"))
                                .clicked()
                            {
                                import = Some((item.path.clone(), false));
                            }
                            if item.format == CanvasFormat::JsonCanvas
                                && import_images_button(ui, self.job.is_none())
                            {
                                import = Some((item.path.clone(), true));
                            }
                        });
                        ui.vertical(|ui| {
                            ui.add(
                                Label::new(RichText::new(item.path.display().to_string()).strong())
                                    .truncate(),
                            );
                            ui.weak(format!(
                                "{}  ·  {} elements",
                                item.format.extension(),
                                item.elements
                            ));
                        });
                    });
                }
            },
        );
        if let Some((path, with_assets)) = import {
            self.import(worker, path, with_assets);
        }
    }
}

fn import_images_button(ui: &mut Ui, available: bool) -> bool {
    ui.add_enabled(available, Button::new("Import with images"))
        .on_hover_text("Restore verified CT image files from the matching .canvas.assets folder. Other files and URLs stay as references.")
        .clicked()
}

fn from_field(value: &str) -> PathBuf {
    PathBuf::from(value.trim().trim_matches('"'))
}
