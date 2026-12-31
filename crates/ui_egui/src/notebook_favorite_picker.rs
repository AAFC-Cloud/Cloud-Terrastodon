use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::favorite_folder_tree::FavoriteFolderTree;
use crate::notebook_return::NotebookReturn;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteRow;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Image;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::Result;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

/// Local navigation for a single waiting input. Filtering never resolves a link.
pub(crate) struct NotebookFavoritePicker {
    link: NotebookReturn,
    tree: FavoriteFolderTree,
    search: String,
    folder: Option<FavoriteFolderId>,
    revision: Option<u64>,
    rows: Vec<FavoriteRow>,
    loading: Option<Receiver<Result<Vec<FavoriteRow>>>>,
}

impl NotebookFavoritePicker {
    pub fn new(link: NotebookReturn) -> Self {
        Self {
            link,
            tree: FavoriteFolderTree::default(),
            search: String::new(),
            folder: None,
            revision: None,
            rows: Vec::new(),
            loading: None,
        }
    }

    pub fn show(&mut self, app: &mut MyApp, ui: &mut Ui) -> bool {
        if !self.link.live(app) {
            return true;
        }
        let library = Arc::clone(&app.favorites.library);
        let demo = app.egui_config.demo_mode;
        ui.set_width((ui.ctx().content_rect().width().min(630.) - 42.).max(1.));
        ui.heading(format!("Favorites for {}", self.link.request.name));
        ui.label(format!(
            "Review a {} before storing it.",
            self.link.request.target.shape()
        ));
        let first = self.revision.is_none();
        let response = ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text("Search favorites")
                .desired_width(f32::INFINITY),
        );
        if first {
            response.request_focus();
        }
        let previous = self.folder;
        self.folder = self
            .folder
            .filter(|folder| library.folder(*folder).is_some());
        ComboBox::from_id_salt("favorites-input-tree")
            .selected_text(
                self.folder
                    .map(|folder| library.path(folder))
                    .unwrap_or_else(|| "All folders".into()),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.folder, None, "All folders");
                if let Some(folder) = self.tree.show(ui, &library, self.folder, 210., None) {
                    self.folder = Some(folder);
                    ui.close();
                }
            });
        if response.changed()
            || self.folder != previous
            || self.revision != Some(library.revision())
        {
            self.rows.clear();
            self.revision = Some(library.revision());
            let snapshot = Arc::clone(&library);
            let search = self.search.clone();
            let folder = self.folder;
            self.loading = Some(launch(ui, move || snapshot.list(folder, &search)));
        }
        if let Some(result) = receive(&mut self.loading) {
            match result {
                Ok(mut rows) => {
                    rows.retain(|row| row.id.favorite().is_some());
                    rows.sort_by_key(|row| {
                        row.id
                            .favorite()
                            .and_then(|id| library.favorite(id))
                            .is_none_or(|item| self.link.reason(&item.address, demo).is_some())
                    });
                    self.rows = rows;
                }
                Err(error) => {
                    app.favorites.error = Some(error.to_string());
                    return true;
                }
            }
        }
        if !app.favorites.ready || self.loading.is_some() {
            ui.spinner();
        } else if self.rows.is_empty() {
            ui.weak("No favorites here. Try another folder or search.");
        }
        let mut chosen = None;
        let height = ui
            .text_style_height(&eframe::egui::TextStyle::Body)
            .max(20.)
            * 2.
            + 8.;
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() * 0.48).min(440.))
            .show_rows(ui, height, self.rows.len(), |ui, range| {
                for row in &self.rows[range] {
                    let Some(id) = row.id.favorite() else {
                        continue;
                    };
                    let Some(item) = library.favorite(id) else {
                        continue;
                    };
                    let reason = self.link.reason(&item.address, demo);
                    ui.push_id(id, |ui| {
                        let icon = Image::new(app.favorite_icon(&item.address))
                            .fit_to_exact_size(Vec2::splat(18.));
                        let button = Button::new((icon, format!("{} · {}", item.name, row.path)))
                            .truncate()
                            .frame_when_inactive(false);
                        if ui
                            .add_enabled(reason.is_none(), button)
                            .on_hover_text(row.address.as_deref().unwrap_or_default())
                            .clicked()
                        {
                            chosen = Some(id);
                        }
                        ui.add(
                            eframe::egui::Label::new(
                                reason
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| app.favorite_scope_label(&item.address)),
                            )
                            .truncate(),
                        );
                    });
                }
            });
        if let Some(id) = chosen {
            app.submit_prompt_favorite(id, self.link.clone());
            ui.ctx().request_repaint();
            return true;
        }
        ui.button("Cancel").clicked()
    }
}
