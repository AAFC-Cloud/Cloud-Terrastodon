use crate::app::MyApp;
use crate::favorite_batch::FavoriteBatch;
use crate::favorite_editor::FavoriteEditor;
use crate::favorite_preview::FavoritePreview;
use crate::notebook_favorite_picker::NotebookFavoritePicker;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteFormat;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::FavoriteItemId;
use cloud_terrastodon_shell::NavigationAddress;
use eframe::egui::Align2;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Id;
use eframe::egui::Modal;
use eframe::egui::Pos2;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use std::sync::Arc;

pub(crate) enum FavoriteDialog {
    Edit(Box<FavoriteEditor>),
    Preview(Box<FavoritePreview>),
    OpenAll(Box<FavoriteBatch>),
    Pick(Box<NotebookFavoritePicker>),
    Choose {
        matches: Vec<FavoriteId>,
        remove: bool,
    },
    Folder {
        folder: FavoriteFolderId,
        rename: bool,
        name: String,
        revision: u64,
    },
    Delete {
        items: Vec<FavoriteItemId>,
        count: usize,
        revision: u64,
    },
}

impl MyApp {
    pub(crate) fn favorite_dialog(&mut self, dialog: FavoriteDialog) {
        self.favorites
            .dialogs
            .entry(self.tabs.active_window())
            .or_insert(dialog);
    }

    pub(crate) fn new_favorite(
        &mut self,
        name: String,
        address: Option<NavigationAddress>,
        folder: Option<FavoriteFolderId>,
        alternate: Option<NavigationAddress>,
    ) {
        let library = &self.favorites.library;
        let folder = folder
            .or_else(|| {
                self.favorites
                    .preferences
                    .recent
                    .iter()
                    .find(|folder| library.folder(**folder).is_some())
                    .copied()
            })
            .unwrap_or(FavoriteFolderId::Bar);
        match FavoriteEditor::new(None, name, folder, library.revision(), address, alternate) {
            Ok(editor) => self.favorite_dialog(FavoriteDialog::Edit(Box::new(editor))),
            Err(error) => self.favorites.error = Some(error.to_string()),
        }
    }

    pub(crate) fn edit_favorite(&mut self, id: FavoriteId) {
        let library = &self.favorites.library;
        let Some(favorite) = library.favorite(id) else {
            return;
        };
        let Some(folder) = library.parent(id.into()) else {
            return;
        };
        let other = if matches!(favorite.address, NavigationAddress::Portal(_))
            && self.current_favorite_matches().contains(&id)
        {
            self.current_navigation_address()
        } else {
            None
        };
        match FavoriteEditor::new(
            Some(id),
            favorite.name.clone(),
            folder,
            library.revision(),
            Some(favorite.address.clone()),
            other,
        ) {
            Ok(editor) => self.favorite_dialog(FavoriteDialog::Edit(Box::new(editor))),
            Err(error) => self.favorites.error = Some(error.to_string()),
        }
    }

    pub(crate) fn favorite_tab(&mut self, tab: PortalTabId, folder: Option<FavoriteFolderId>) {
        let Some(target) = self.tabs.tab(tab).map(|t| t.target()) else {
            return;
        };
        let Some(content) = self.azure_content_for_tab(tab) else {
            return;
        };
        let devops = target
            .devops_organization()
            .and_then(|org| self.ready_azure_devops_authentication_in(content, org));
        let Some(address) = target
            .navigation_address(
                self.ready_azure_authentication_for(content.authentication),
                devops,
            )
            .or_else(|| target.portable_address())
        else {
            self.favorites.error =
                Some("Choose an account or a supported destination first.".into());
            return;
        };
        let title = self.tab_rail_title_for(Some(tab), target).into_owned();
        let alternate = self
            .navigation_visit(tab)
            .and_then(|visit| visit.origin.clone())
            .map(NavigationAddress::Portal);
        self.new_favorite(title, Some(address), folder, alternate);
    }

    pub(crate) fn can_favorite_current(&self) -> bool {
        self.current_navigation_address().is_some()
            || self.tabs.active().portable_address().is_some()
    }

    pub(crate) fn current_favorite_matches(&self) -> Vec<FavoriteId> {
        let library = &self.favorites.library;
        let Some(address) = self
            .current_navigation_address()
            .or_else(|| self.tabs.active().portable_address())
        else {
            return Vec::new();
        };
        let mut matches = library.matches(&address).to_vec();
        let origin = self
            .navigation_visit(self.tabs.active_id())
            .and_then(|visit| visit.origin.clone());
        for portal in address.portable().into_iter().chain(origin) {
            for &id in library.matches(&NavigationAddress::Portal(portal)) {
                if !matches.contains(&id) {
                    matches.push(id);
                }
            }
        }
        matches
    }

    pub(crate) fn favorite_star(&mut self, ui: &Ui, shortcut: bool) {
        if !self.favorites.can_edit()
            || self
                .favorites
                .dialogs
                .contains_key(&self.tabs.active_window())
        {
            return;
        }
        let matches = self.current_favorite_matches();
        match matches.as_slice() {
            [] => self.favorite_tab(self.tabs.active_id(), None),
            [id] if shortcut => self.remove_favorites(ui, vec![(*id).into()]),
            [id] => self.edit_favorite(*id),
            _ => self.favorite_dialog(FavoriteDialog::Choose {
                matches,
                remove: shortcut,
            }),
        }
    }

    pub(crate) fn favorite_folder_dialog(&mut self, folder: FavoriteFolderId, rename: bool) {
        let library = &self.favorites.library;
        let name = if rename {
            library.name(folder.into()).unwrap_or_default().to_owned()
        } else {
            String::new()
        };
        self.favorite_dialog(FavoriteDialog::Folder {
            folder,
            rename,
            name,
            revision: library.revision(),
        });
    }

    pub(crate) fn remove_favorites(&mut self, ui: &Ui, items: Vec<FavoriteItemId>) {
        let library = &self.favorites.library;
        match library.removal_count(&items) {
            Ok(count) if count > 1 => self.favorite_dialog(FavoriteDialog::Delete {
                items,
                count,
                revision: library.revision(),
            }),
            Ok(_) => self.change_favorites(ui.ctx(), move |library| library.remove(&items, false)),
            Err(error) => self.favorites.error = Some(error.to_string()),
        }
    }

    fn favorite_feedback(&mut self, ui: &mut Ui) {
        if self.favorites.writing || self.favorites.exporting.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.favorites.writing {
                    "Saving favorites…"
                } else {
                    "Exporting favorites…"
                });
            });
        }
        if let Some(error) = &self.favorites.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
            ui.horizontal(|ui| {
                if ui.button("Reload favorites").clicked() {
                    self.favorites.reload = true;
                    ui.ctx().request_repaint();
                }
                if ui.button("Dismiss").clicked() {
                    self.favorites.error = None;
                }
            });
        } else if let Some(notice) = self.favorites.notice.clone() {
            ui.horizontal(|ui| {
                ui.label(notice);
                if let Some(previous) = self.favorites.undo.clone()
                    && ui
                        .add_enabled(self.favorites.can_edit(), Button::new("Undo"))
                        .clicked()
                {
                    self.change_favorites(ui.ctx(), move |library| library.restoring(&previous));
                }
                if ui.button("×").on_hover_text("Dismiss").clicked() {
                    self.favorites.notice = None;
                }
            });
        }
    }

    pub(crate) fn show_favorites_dialog(&mut self, ui: &mut Ui, window: PortalWindowId) {
        let Some(mut dialog) = self.favorites.dialogs.remove(&window) else {
            if (self.favorites.error.is_some()
                || self.favorites.notice.is_some()
                || self.favorites.writing
                || self.favorites.exporting.is_some())
                && ui.input(|i| i.focused)
            {
                eframe::egui::Area::new(Id::new(("favorite-notice", window)))
                    .anchor(Align2::RIGHT_BOTTOM, [-16., -48.])
                    .order(eframe::egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        eframe::egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.set_max_width(420.);
                            self.favorite_feedback(ui);
                        });
                    });
            }
            return;
        };
        let library = Arc::clone(&self.favorites.library);
        let mut close = false;
        let id = Id::new(("favorite-editor", window));
        let mut modal = Modal::new(id);
        if matches!(&dialog, FavoriteDialog::Edit(editor) if !editor.full) {
            let anchor = Id::new(("favorite-anchor", window, self.tabs.active_id()));
            if let Some((frame, position)) = ui.data(|data| data.get_temp::<(u64, Pos2)>(anchor))
                && frame == ui.ctx().cumulative_frame_nr()
            {
                let offset =
                    position - ui.ctx().content_rect().right_top() + eframe::egui::vec2(0., 5.);
                modal = modal
                    .area(Modal::default_area(id).anchor(Align2::RIGHT_TOP, offset))
                    .backdrop_color(Color32::from_black_alpha(18));
            }
        }
        let busy = self.favorites.busy();
        let modal = modal.show(ui.ctx(), |ui| {
            ui.add_enabled_ui(
                self.favorites.saving_dialog != Some(window),
                |ui| match &mut dialog {
                    FavoriteDialog::OpenAll(batch) => close = batch.show(self, ui),
                    FavoriteDialog::Preview(preview) => close = preview.show(self, ui),
                    FavoriteDialog::Edit(editor) => close = editor.show(self, ui),
                    FavoriteDialog::Pick(picker) => close = picker.show(self, ui),
                    FavoriteDialog::Choose { matches, remove } => {
                        ui.heading(if *remove {
                            "Remove which favorite?"
                        } else {
                            "Edit favorite"
                        });
                        ScrollArea::vertical().max_height(280.).show(ui, |ui| {
                            for &id in matches.iter() {
                                if let Some(favorite) = library.favorite(id)
                                    && let Some(parent) = library.parent(id.into())
                                {
                                    let label = format!(
                                        "{} · {}\n{}",
                                        favorite.name,
                                        FavoriteFormat::of(&favorite.address).label(),
                                        library.path(parent)
                                    );
                                    if ui.push_id(id, |ui| ui.button(label)).inner.clicked() {
                                        if *remove {
                                            self.remove_favorites(ui, vec![id.into()]);
                                        } else {
                                            self.edit_favorite(id);
                                        }
                                    }
                                }
                            }
                        });
                        close = ui.button("Cancel").clicked();
                    }
                    FavoriteDialog::Folder {
                        folder,
                        rename,
                        name,
                        revision,
                    } => {
                        ui.heading(if *rename {
                            "Rename folder"
                        } else {
                            "Add folder"
                        });
                        ui.label(library.path(*folder));
                        let enter = ui.text_edit_singleline(name).lost_focus()
                            && ui.input(|i| i.key_pressed(eframe::egui::Key::Enter));
                        if *revision != library.revision() {
                            ui.label("Favorites changed. Reopen this folder to continue.");
                        }
                        ui.horizontal(|ui| {
                            close = ui.button("Cancel").clicked();
                            let enabled = self.favorites.can_edit()
                                && !name.trim().is_empty()
                                && *revision == library.revision();
                            if ui.add_enabled(enabled, Button::new("Save")).clicked()
                                || enabled && enter
                            {
                                let (folder, rename, name) = (*folder, *rename, name.clone());
                                self.change_favorites(ui.ctx(), move |library| {
                                    if rename {
                                        library.rename_folder(folder, &name)
                                    } else {
                                        Ok(library.add_folder(folder, &name)?.0)
                                    }
                                });
                            }
                        });
                    }
                    FavoriteDialog::Delete {
                        items,
                        count,
                        revision,
                    } => {
                        ui.heading(format!("Delete {count} items?"));
                        ui.label(format!(
                        "Includes {} nested items. The underlying resources will remain unchanged.",
                        count.saturating_sub(items.len())
                    ));
                        for id in items.iter().take(8) {
                            ui.label(library.name(*id).unwrap_or_default());
                        }
                        close = ui.button("Cancel").clicked();
                        if ui
                            .add_enabled(
                                self.favorites.can_edit() && *revision == library.revision(),
                                Button::new("Delete"),
                            )
                            .clicked()
                        {
                            let items = items.clone();
                            self.change_favorites(ui.ctx(), move |library| {
                                library.remove(&items, true)
                            });
                        }
                    }
                },
            );
            if self.favorites.error.is_some()
                || self.favorites.writing
                || self.favorites.exporting.is_some()
            {
                self.favorite_feedback(ui);
            }
        });
        if !busy && (self.favorites.writing || self.favorites.exporting.is_some()) {
            self.favorites.saving_dialog = Some(window);
        }
        if modal.should_close() && self.favorites.saving_dialog != Some(window) {
            close = match &mut dialog {
                FavoriteDialog::Edit(editor) => editor.cancel(),
                _ => true,
            };
        }
        if !close {
            self.favorites.dialogs.entry(window).or_insert(dialog);
        }
    }
}
