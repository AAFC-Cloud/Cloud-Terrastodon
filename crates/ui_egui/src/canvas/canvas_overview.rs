use super::canvas_file_command::CanvasFileCommand;
use super::canvas_library::CanvasLibrary;
use super::canvas_overview_renderer::CanvasOverviewRenderer;
use super::canvas_painter::ACCENT;
use super::canvas_result::CanvasResult;
use super::canvas_worker::CanvasWorker;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_excalidraw::CanvasFormat;
use cloud_terrastodon_excalidraw::CanvasScene;
use cloud_terrastodon_excalidraw::CanvasTitle;
use cloud_terrastodon_ui_shell::reflected_value_presentation::ReflectedValuePresentation;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;
use eframe::egui::vec2;
use std::collections::HashMap;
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
                    CanvasFileCommand::Open.shortcut_text().unwrap_or_default()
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
        ui.style_mut().interaction.selectable_labels = false;
        let wide = ui.available_width() > 635.;
        let thumb_width = if wide { 156.0 } else { 105.0 };
        let columns = [
            ReflectedTableColumn::new("Last view", "title")
                .with_key(CanvasOverviewRenderer::PREVIEW_COLUMN_KEY)
                .with_width(thumb_width),
            ReflectedTableColumn::new("Drawing", "title")
                .with_key(CanvasOverviewRenderer::TITLE_COLUMN_KEY),
            ReflectedTableColumn::new("Elements", "elements").with_width(105.0),
            ReflectedTableColumn::new("Edited", "revision.saved_at")
                .with_width(164.0)
                .with_presentation(ReflectedValuePresentation::LocalDateTime),
            ReflectedTableColumn::new("Revision", "revision.number")
                .with_width(96.0)
                .hidden_by_default(),
            ReflectedTableColumn::new("Change", "revision.change")
                .with_width(180.0)
                .groupable()
                .hidden_by_default(),
            ReflectedTableColumn::new("ID", "id")
                .with_width(240.0)
                .hidden_by_default(),
        ];
        let table = ReflectedTable::new("canvas-overview", &columns)
            .without_selection()
            .initially_unsorted()
            .with_row_height(if wide { 99.0 } else { 76.0 })
            .with_search_hint("Filter by title")
            .with_result_count();
        let synced_search_id = ui.id().with("canvas-overview-synced-search");
        let last_synced = ui
            .data(|data| data.get_temp::<String>(synced_search_id))
            .unwrap_or_default();
        if self.search != last_synced {
            table.set_search_text(ui, self.search.clone());
        }
        let mut renderer = CanvasOverviewRenderer::new(
            &mut self.editors,
            &mut self.textures,
            &mut self.loading,
            &self.load_error,
            &self.store,
            wide,
        );
        let open = table.show_explorable_with_cells(
            ui,
            &self.rows,
            |row| Id::new(("canvas-overview-row", row.id)),
            &mut HashMap::new(),
            &mut renderer,
        );
        self.search = table.search_text(ui);
        ui.data_mut(|data| data.insert_temp(synced_search_id, self.search.clone()));
        open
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
