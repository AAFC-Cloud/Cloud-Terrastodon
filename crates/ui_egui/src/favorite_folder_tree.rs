use crate::app::MyApp;
use crate::favorite_transfer::FavoriteTransfer;
use crate::icons::navigation_icon;
use cloud_terrastodon_iconography::NavigationIcon;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoritesLibrary;
use eframe::egui::Atom;
use eframe::egui::Button;
use eframe::egui::Image;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;
use eframe::egui::collapsing_header::paint_default_icon;
use std::collections::HashSet;

/// The same iterative folder picker serves the manager, editor and notebook.
#[derive(Clone, Default)]
pub(crate) struct FavoriteFolderTree {
    collapsed: HashSet<FavoriteFolderId>,
    revision: Option<u64>,
    visible: Vec<(FavoriteFolderId, usize, bool)>,
}

impl FavoriteFolderTree {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        library: &FavoritesLibrary,
        selected: Option<FavoriteFolderId>,
        height: f32,
        mut manager: Option<&mut MyApp>,
    ) -> Option<FavoriteFolderId> {
        if self.revision != Some(library.revision()) {
            self.visible.clear();
            let mut collapsed = None;
            for (id, depth) in library.tree() {
                let Some(folder) = id.folder() else { continue };
                if collapsed.is_some_and(|level| depth > level) {
                    continue;
                }
                let expandable = library
                    .folder(folder)
                    .is_some_and(|f| f.children.iter().any(|id| id.folder().is_some()));
                self.visible.push((folder, depth, expandable));
                collapsed = self.collapsed.contains(&folder).then_some(depth);
            }
            self.revision = Some(library.revision());
        }
        let mut picked = None;
        let row_height = ui.spacing().interact_size.y.max(23.);
        ScrollArea::vertical()
            .max_height(height)
            .id_salt("favorite-folders")
            .show_rows(ui, row_height, self.visible.len(), |ui, range| {
                for &(folder, depth, expandable) in &self.visible[range] {
                    let Some(info) = library.folder(folder) else {
                        continue;
                    };
                    ui.push_id(folder, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(
                                (depth as f32 * 13.).min((ui.available_width() - 100.).max(0.)),
                            );
                            let collapsed = self.collapsed.contains(&folder);
                            if expandable {
                                let label = if collapsed {
                                    "Expand folder"
                                } else {
                                    "Collapse folder"
                                };
                                let response = ui
                                    .add(
                                        Button::new("")
                                            .frame(false)
                                            .min_size(Vec2::new(19., row_height)),
                                    )
                                    .on_hover_text(label);
                                response.widget_info(|| {
                                    WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label)
                                });
                                let mut triangle = response.clone();
                                triangle.rect = eframe::egui::Rect::from_center_size(
                                    response.rect.center(),
                                    Vec2::splat(11.),
                                );
                                paint_default_icon(ui, if collapsed { 0. } else { 1. }, &triangle);
                                if response.clicked() {
                                    self.revision = None;
                                    if collapsed {
                                        self.collapsed.remove(&folder);
                                    } else {
                                        self.collapsed.insert(folder);
                                    }
                                }
                            } else {
                                ui.add_space(19. + ui.spacing().item_spacing.x);
                            }
                            let icon = Image::new(navigation_icon(NavigationIcon::FAVORITE_FOLDER))
                                .fit_to_exact_size(Vec2::splat(16.));
                            let button = Button::selectable(
                                selected == Some(folder),
                                (icon, info.name.as_str(), Atom::grow()),
                            )
                            .truncate()
                            .min_size(Vec2::new(ui.available_width(), row_height));
                            let response = ui.add(button).on_hover_text_at_pointer(&info.name);
                            if response.clicked() {
                                picked = Some(folder);
                            }
                            if let Some(app) = manager.as_deref_mut() {
                                response
                                    .context_menu(|ui| app.favorite_item_menu(ui, folder.into()));
                                FavoriteTransfer::drop_into(app, ui, &response, folder, None);
                            }
                        });
                    });
                }
            });
        picked
    }
}
