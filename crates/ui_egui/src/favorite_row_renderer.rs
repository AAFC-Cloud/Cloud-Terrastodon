use crate::app::MyApp;
use crate::favorite_transfer::FavoriteTransfer;
use crate::icons::navigation_icon;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_iconography::NavigationIcon;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteItemId;
use cloud_terrastodon_shell::FavoriteRow;
use cloud_terrastodon_ui_shell::reflected_table_cell_renderer::ReflectedTableCellRenderer;
use eframe::egui::Atom;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Image;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::sync::Arc;

/// The grip moves library entries. Dragging a destination name opens a page.
pub(crate) struct FavoriteRowRenderer<'a> {
    pub app: &'a mut MyApp,
    pub picked: Option<FavoriteFolderId>,
    pub selected: &'a [FavoriteItemId],
    pub allow_reorder: bool,
    pub order: &'a mut Vec<FavoriteItemId>,
    pub total: usize,
}

impl<'row> ReflectedTableCellRenderer<'row, PortalTabOpen> for FavoriteRowRenderer<'_> {
    fn row_order(
        &mut self,
        rows: &mut dyn Iterator<Item = ReflectedValue<'row>>,
        source_order: bool,
    ) {
        self.order.clear();
        self.order
            .extend(rows.filter_map(|row| Some(row.get::<FavoriteRow>()?.id)));
        self.allow_reorder &= source_order && self.order.len() == self.total;
    }

    fn show_cell(
        &mut self,
        ui: &mut Ui,
        column: &ReflectedTableColumn,
        row: ReflectedValue<'row>,
    ) -> Option<Option<PortalTabOpen>> {
        let row = row.get::<FavoriteRow>()?;
        let library = Arc::clone(&self.app.favorites.library);
        let item = row.id;
        match column.key() {
            "name" => {
                ui.push_id(("favorite-name", item), |ui| {
                    ui.horizontal(|ui| {
                        if !item.is_root() {
                            let grip = ui
                                .add_enabled(
                                    self.app.favorites.can_edit(),
                                    Button::new("")
                                        .min_size(Vec2::new(15., 22.))
                                        .frame(false)
                                        .sense(Sense::drag()),
                                )
                                .on_hover_cursor(CursorIcon::Grab)
                                .on_hover_text("Drag to move or use Cut and Paste.");
                            for x in [-2.5, 2.5] {
                                for y in [-5., 0., 5.] {
                                    ui.painter().circle_filled(
                                        grip.rect.center() + Vec2::new(x, y),
                                        1.2,
                                        ui.style().interact(&grip).fg_stroke.color,
                                    );
                                }
                            }
                            if grip.drag_started() {
                                let items = if self.selected.contains(&item) {
                                    self.selected.to_vec()
                                } else {
                                    vec![item]
                                };
                                grip.dnd_set_drag_payload(FavoriteTransfer::new(
                                    self.app, items, true,
                                ));
                            }
                            if self.allow_reorder
                                && let Some(parent) = row.parent
                            {
                                FavoriteTransfer::drop_into(
                                    self.app,
                                    ui,
                                    &grip,
                                    parent,
                                    Some(item),
                                );
                            }
                        }
                        let icon = item
                            .favorite()
                            .and_then(|id| library.favorite(id))
                            .map(|entry| self.app.favorite_icon(&entry.address))
                            .unwrap_or_else(|| navigation_icon(NavigationIcon::FAVORITE_FOLDER));
                        let image = Image::new(icon).fit_to_exact_size(Vec2::splat(16.));
                        let label = Button::new((image, row.name.as_str(), Atom::grow()))
                            .frame(false)
                            .truncate()
                            .min_size(Vec2::new(ui.available_width(), 24.));
                        let response = ui.add(label).on_hover_text(format!(
                            "{}\n{}",
                            row.name,
                            row.address.as_deref().unwrap_or(&row.path)
                        ));
                        if let Some(folder) = item.folder() {
                            if response.clicked() {
                                self.picked = Some(folder);
                            }
                            FavoriteTransfer::drop_into(self.app, ui, &response, folder, None);
                        } else if let Some(id) = item.favorite() {
                            self.app.favorite_link(ui, &response, id, false);
                        }
                        response.context_menu(|ui| self.app.favorite_item_menu(ui, item));
                    });
                });
            }
            "actions" => {
                ui.push_id(("favorite-actions", item), |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("…", |ui| self.app.favorite_item_menu(ui, item))
                            .response
                            .on_hover_text("More actions");
                        if !item.is_root()
                            && ui
                                .add_enabled(
                                    self.app.favorites.can_edit(),
                                    Button::new("×").frame(false),
                                )
                                .on_hover_text("Delete from favorites")
                                .clicked()
                        {
                            self.app.remove_favorites(ui, vec![item]);
                        }
                    });
                });
            }
            "address" | "scope" | "path" => {
                let value = match column.key() {
                    "address" => row.address.as_deref().unwrap_or("Folder"),
                    "scope" => row.scope.as_deref().unwrap_or_default(),
                    _ => &row.path,
                };
                let friendly = (column.key() == "scope")
                    .then(|| {
                        item.favorite()
                            .and_then(|id| library.favorite(id))
                            .map(|f| self.app.favorite_scope_label(&f.address))
                    })
                    .flatten();
                let response = ui
                    .add(eframe::egui::Label::new(friendly.as_deref().unwrap_or(value)).truncate())
                    .on_hover_text(value);
                response.context_menu(|ui| self.app.favorite_item_menu(ui, item));
            }
            _ => return None,
        }
        Some(None)
    }
}
