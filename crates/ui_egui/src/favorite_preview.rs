use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::favorite_dialog::FavoriteDialog;
use crate::favorite_operation::FavoriteOperation;
use crate::navigation_visit::NavigationVisit;
use crate::reviewed_favorites::ReviewedFavorites;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::FavoritesLibrary;
use eframe::egui::Button;
use eframe::egui::Label;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

pub(crate) struct FavoritePreview {
    operation: FavoriteOperation,
    folder: FavoriteFolderId,
    revision: u64,
    all: bool,
    path: String,
    error: Option<String>,
    loading: Option<Receiver<Result<ReviewedFavorites>>>,
    review: Option<ReviewedFavorites>,
    remove: HashSet<FavoriteId>,
    inspected: usize,
    unresolved: HashSet<FavoriteId>,
}

impl MyApp {
    pub(crate) fn favorite_organize_menu(&mut self, ui: &mut Ui, folder: FavoriteFolderId) {
        for operation in [
            FavoriteOperation::Sort,
            FavoriteOperation::Import,
            FavoriteOperation::Export,
            FavoriteOperation::Duplicates,
        ] {
            if ui
                .add_enabled(self.favorites.can_edit(), Button::new(operation.label()))
                .clicked()
            {
                let mut preview = FavoritePreview {
                    operation,
                    folder,
                    revision: self.favorites.library.revision(),
                    all: true,
                    path: String::new(),
                    error: None,
                    loading: None,
                    review: None,
                    remove: HashSet::new(),
                    inspected: 0,
                    unresolved: HashSet::new(),
                };
                if !operation.uses_file() {
                    preview.prepare(ui, &self.favorites.library);
                }
                self.favorite_dialog(FavoriteDialog::Preview(Box::new(preview)));
                ui.close();
            }
        }
    }
}

impl FavoritePreview {
    fn prepare(&mut self, ui: &Ui, library: &Arc<FavoritesLibrary>) {
        let library = Arc::clone(library);
        let (operation, folder, all, path) = (
            self.operation,
            self.folder,
            self.all,
            PathBuf::from(self.path.trim()),
        );
        self.error = None;
        self.review = None;
        self.inspected = 0;
        self.unresolved.clear();
        self.loading = Some(launch(ui, move || {
            ReviewedFavorites::prepare(library, operation, folder, all, &path)
        }));
    }

    pub fn show(&mut self, app: &mut MyApp, ui: &mut Ui) -> bool {
        ui.set_width((ui.ctx().content_rect().width() - 48.).clamp(1., 680.));
        ui.heading(self.operation.label());
        let current = Arc::clone(&app.favorites.library);
        if self.revision != current.revision() {
            ui.label("The library changed. Close and preview the new revision.");
            return ui.button("Close").clicked();
        }
        if let Some(result) = receive(&mut self.loading) {
            match result {
                Ok(review) => self.review = Some(review),
                Err(error) => self.error = Some(format!("{error:#}")),
            }
        }
        let import = self.operation == FavoriteOperation::Import;
        let export = self.operation == FavoriteOperation::Export;
        if self.operation.uses_file() {
            if self.review.is_none() && self.loading.is_none() {
                ui.label(if import {
                    "Select a native favorites file. Existing entries keep their IDs."
                } else {
                    "Choose a new file. Exports include names, addresses and account identifiers."
                });
                ui.add(
                    TextEdit::singleline(&mut self.path)
                        .hint_text("Path to favorites.json")
                        .desired_width(f32::INFINITY),
                );
                ui.radio_value(
                    &mut self.all,
                    true,
                    if import {
                        "Keep the two root folders"
                    } else {
                        "Entire collection"
                    },
                );
                ui.radio_value(
                    &mut self.all,
                    false,
                    format!(
                        "{} {}",
                        if import { "Merge into" } else { "Only" },
                        current.path(self.folder)
                    ),
                );
                if ui
                    .add_enabled(!self.path.trim().is_empty(), Button::new("Preview"))
                    .clicked()
                {
                    self.prepare(ui, &current);
                }
            } else {
                ui.horizontal(|ui| {
                    if ui.button("Change file or folder").clicked() {
                        self.review = None;
                        self.loading = None;
                    }
                    ui.add(Label::new(&self.path).truncate())
                        .on_hover_text(&self.path);
                });
            }
        }
        if self.loading.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Preparing preview…");
            });
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let Some(review) = self.review.as_ref() else {
            return ui.button("Cancel").clicked();
        };
        let duplicates = self.operation == FavoriteOperation::Duplicates;
        if import {
            let end = (self.inspected + 128).min(review.rows.len());
            for row in &review.rows[self.inspected..end] {
                if let Some(id) = row.id.favorite()
                    && let Some(f) = review.library.favorite(id)
                    && f.address.authentication().is_some()
                    && NavigationVisit::new(&f.address, None)
                        .and_then(|visit| visit.check(app))
                        .is_err()
                {
                    self.unresolved.insert(id);
                }
            }
            self.inspected = end;
            if end < review.rows.len() {
                ui.ctx().request_repaint();
                ui.label(format!(
                    "Checking saved account references {end} / {}",
                    review.rows.len()
                ));
            } else if !self.unresolved.is_empty() {
                ui.colored_label(ui.visuals().warn_fg_color,format!("{} unavailable account references. They will stay pinned until you explicitly repair them.",self.unresolved.len()));
            }
            ui.label("Each entry receives a new ID. Copies in different folders stay separate.");
        } else if duplicates {
            ui.label("Check the copies to remove. Keep at least one entry per address. Folders stay in place.");
        } else if !export {
            ui.label(format!("New order in {}", current.path(self.folder)));
        }
        let row_height = ui.text_style_height(&TextStyle::Body) * 2. + 10.;
        ui.strong(format!("{} entries", review.rows.len()));
        ScrollArea::vertical()
            .id_salt("preview")
            .max_height(ui.ctx().content_rect().height() * 0.43)
            .show_rows(ui, row_height, review.rows.len(), |ui, range| {
                for row in &review.rows[range] {
                    ui.push_id(row.id, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(group) = review.duplicate_group.get(&row.id)
                                && let Some(id) = row.id.favorite()
                            {
                                let mut remove = self.remove.contains(&id);
                                if ui
                                    .checkbox(&mut remove, format!("Remove · Set {group}"))
                                    .changed()
                                {
                                    if remove {
                                        self.remove.insert(id);
                                    } else {
                                        self.remove.remove(&id);
                                    }
                                }
                            }
                            if row
                                .id
                                .favorite()
                                .is_some_and(|id| self.unresolved.contains(&id))
                            {
                                ui.colored_label(ui.visuals().warn_fg_color, "Repair");
                            }
                            let title = format!("{} / {}", row.path, row.name);
                            ui.add(Label::new(&title).truncate()).on_hover_text(title);
                        });
                        let mut detail = row.address.clone().unwrap_or_else(|| "Folder".into());
                        if let Some(old) = review.imported_from.get(&row.id) {
                            let copies = row
                                .id
                                .favorite()
                                .and_then(|id| review.library.favorite(id))
                                .map_or(0, |f| review.library.matches(&f.address).len());
                            let count = if copies > 1 {
                                format!("{copies} copies · ")
                            } else {
                                String::new()
                            };
                            detail = format!("{count}{old} → {} · {detail}", row.id);
                        }
                        ui.add(Label::new(&detail).truncate()).on_hover_text(detail);
                    });
                }
            });
        let ready = app.favorites.can_edit()
            && (!import || self.inspected == review.rows.len())
            && (export || !review.rows.is_empty())
            && (!duplicates || !self.remove.is_empty());
        let mut close = false;
        ui.horizontal_wrapped(|ui| {
            close = ui.button("Cancel").clicked();
            let label = if duplicates {
                format!("Remove {} copies", self.remove.len())
            } else {
                self.operation.label().to_owned()
            };
            if ui.add_enabled(ready, Button::new(label)).clicked() {
                let snapshot = Arc::clone(&review.library);
                let revision = self.revision;
                if export {
                    let path = PathBuf::from(self.path.trim());
                    let store = app.favorites.store.clone();
                    app.favorites.error = None;
                    app.favorites.exporting = Some(launch(ui, move || {
                        ensure!(
                            store.load()?.revision() == revision,
                            "Favorites changed. Review the export again."
                        );
                        store.write_export(&path, &snapshot)
                    }));
                } else {
                    let remove = self.remove.iter().copied().collect::<Vec<_>>();
                    app.change_favorites(ui.ctx(), move |library| {
                        ensure!(
                            library.revision() == revision,
                            "Favorites changed. Review the changes again."
                        );
                        if duplicates {
                            library.remove_duplicates(&remove)
                        } else {
                            Ok(Arc::unwrap_or_clone(snapshot))
                        }
                    });
                }
            }
        });
        close
    }
}
