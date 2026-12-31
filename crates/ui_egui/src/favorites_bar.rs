use crate::app::MyApp;
use crate::favorite_transfer::FavoriteTransfer;
use crate::icons::navigation_icon;
use crate::icons::page_icon;
use crate::icons::portal_target_icon;
use crate::navigation_disposition::NavigationDisposition;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_iconography::NavigationIcon;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteFormat;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::FavoriteItemId;
use cloud_terrastodon_shell::NavigationAddress;
use cloud_terrastodon_shell::PortalLocation;
use cloud_terrastodon_ui_shell::portal_shell::consume_exact_shortcut;
use eframe::egui::Atom;
use eframe::egui::Button;
use eframe::egui::Image;
use eframe::egui::ImageSource;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modifiers;
use eframe::egui::Popup;
use eframe::egui::Response;
use eframe::egui::ScrollArea;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::containers::menu::MenuButton;
use eframe::egui::containers::menu::SubMenuButton;
use std::sync::Arc;

pub(crate) fn vertical_tabs_shortcut() -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT, Key::B)
}

fn visible_prefix(widths: &[f32], available: f32, overflow: f32) -> usize {
    if widths.iter().sum::<f32>() <= available {
        return widths.len();
    }
    let mut used = overflow;
    widths
        .iter()
        .take_while(|&&width| {
            used += width;
            used <= available
        })
        .count()
}

fn label_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.into(),
            TextStyle::Button.resolve(ui.style()),
            ui.visuals().text_color(),
        )
        .size()
        .x
        + 2. * ui.spacing().button_padding.x
        + ui.spacing().item_spacing.x
        + 24.
}

impl MyApp {
    pub(crate) fn favorite_shortcuts(&mut self, ui: &Ui) {
        if ui.ctx().egui_wants_keyboard_input() || ui.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let (toggle, edit) = ui.input_mut(|input| {
            (
                consume_exact_shortcut(
                    input,
                    &KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::B),
                ),
                !matches!(self.tabs.active(), PortalTabTarget::Canvas { .. })
                    && consume_exact_shortcut(
                        input,
                        &KeyboardShortcut::new(Modifiers::CTRL, Key::D),
                    ),
            )
        });
        if toggle {
            self.favorites.preferences.bar_visible ^= true;
            ui.ctx().request_repaint();
        }
        if edit && self.can_favorite_current() {
            self.favorite_star(ui, true);
        }
    }

    pub(crate) fn favorite_tooltip(&self, ids: &[FavoriteId]) -> String {
        if !self.favorites.ready {
            return "Loading favorites".into();
        }
        if !self.can_favorite_current() {
            return "Choose a supported page and account to save this location".into();
        }
        if ids.is_empty() {
            return "Add favorite  ·  Ctrl+D".into();
        }
        let library = &self.favorites.library;
        let mut label = String::from("Edit favorite  ·  Ctrl+D to remove");
        for &id in ids {
            if let Some(favorite) = library.favorite(id)
                && let Some(folder) = library.parent(id.into())
            {
                label.push_str(&format!(
                    "\n{} · {}",
                    library.path(folder),
                    FavoriteFormat::of(&favorite.address).label()
                ));
            }
        }
        label
    }

    /// Use current friendly names for display, keeping the stable ID for
    /// matching, export and copy. This lookup never reads a service.
    pub(crate) fn favorite_scope_label(&self, address: &NavigationAddress) -> String {
        let Some(scope) = address.authentication() else {
            return address.scope_label();
        };
        let (id, detail) = match scope {
            AzureDevOpsAuthSelection::Bearer(bearer) => (
                bearer.account_id,
                format!("{} · {}", bearer.auth_source, bearer.tenant_id),
            ),
            AzureDevOpsAuthSelection::PersonalAccessToken { account_id } => {
                (account_id, "PAT".to_owned())
            }
        };
        let account = self
            .portal_account_alias(id)
            .map_or_else(|| id.to_string(), ToString::to_string);
        format!("{account} · {detail}")
    }

    pub(crate) fn favorite_icon(&self, address: &NavigationAddress) -> ImageSource<'static> {
        match address {
            NavigationAddress::Portal(PortalLocation::WorkItem { .. }) => {
                page_icon(PortalPage::AzureDevOpsOrganizations)
            }
            NavigationAddress::Portal(PortalLocation::ResourceGroup { .. }) => {
                page_icon(PortalPage::ResourceGroups)
            }
            _ => PortalTabTarget::from_navigation_address(address).map_or_else(
                |_| navigation_icon(NavigationIcon::FAVORITES),
                |target| portal_target_icon(self, &target),
            ),
        }
    }

    pub(crate) fn show_favorites_bar(&mut self, ui: &mut Ui) {
        if !self.favorites.preferences.bar_visible {
            return;
        }
        let snapshot = Arc::clone(&self.favorites.library);
        let Some(root) = snapshot.folder(FavoriteFolderId::Bar) else {
            return;
        };
        ui.push_id(
            (
                "favorites-bar",
                self.tabs.active_window(),
                self.tabs.active_pane(),
                self.tabs.active_id(),
            ),
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    ui.set_min_height(22.);
                    let other = label_width(ui, "Other favorites") + 8.;
                    let overflow = label_width(ui, "»");
                    let available = ui.available_width();
                    if available < other + overflow + 10. {
                        ui.menu_button("★", |ui| {
                            for root in FavoriteFolderId::ROOTS {
                                self.favorite_button(ui, root.into(), None);
                            }
                            self.favorite_menu_commands(ui, FavoriteFolderId::Bar);
                        })
                        .response
                        .on_hover_text("Favorites");
                        return;
                    }
                    // Stop measuring at the first overflow. Scrolling the
                    // overflow menu lays out the remaining visible labels.
                    let mut widths = Vec::new();
                    let mut used = other;
                    for &id in &root.children {
                        let width =
                            label_width(ui, snapshot.name(id).unwrap_or_default()).min(190.);
                        widths.push(width);
                        used += width;
                        if used > available {
                            break;
                        }
                    }
                    let visible = visible_prefix(&widths, available - other, overflow);
                    for (&item, &width) in root.children.iter().zip(&widths).take(visible) {
                        self.favorite_button(ui, item, Some(width));
                    }
                    if visible < root.children.len() {
                        ui.push_id("overflow", |ui| {
                            ui.menu_button("»", |ui| {
                                self.favorite_menu_items(ui, &root.children[visible..])
                            })
                            .response
                            .on_hover_text("More favorites");
                        });
                    }
                    if root.children.is_empty() && available > other + 205. {
                        if ui
                            .add_enabled(
                                self.can_favorite_current() && self.favorites.can_edit(),
                                Button::new("Add this page").frame(false),
                            )
                            .clicked()
                        {
                            self.favorite_tab(self.tabs.active_id(), Some(FavoriteFolderId::Bar));
                        }
                        if ui
                            .add_enabled(
                                self.favorites.can_edit(),
                                Button::new("Add folder").frame(false),
                            )
                            .clicked()
                        {
                            self.favorite_folder_dialog(FavoriteFolderId::Bar, false);
                        }
                    }
                    let gap = (ui.available_width() - other).max(0.);
                    if gap > 0. {
                        ui.allocate_response(Vec2::new(gap, 20.), eframe::egui::Sense::click())
                            .context_menu(|ui| {
                                self.favorite_open_menu(ui, FavoriteFolderId::Bar);
                                self.favorite_menu_commands(ui, FavoriteFolderId::Bar)
                            });
                    }
                    self.favorite_button(ui, FavoriteFolderId::Other.into(), Some(other - 4.));
                });
            },
        );
    }

    fn favorite_menu_items(&mut self, ui: &mut Ui, items: &[FavoriteItemId]) {
        ui.set_width((ui.ctx().content_rect().width() - 30.).clamp(1., 290.));
        let height = ui.spacing().interact_size.y.max(22.);
        ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() * 0.46).min(430.))
            .show_rows(ui, height, items.len(), |ui, range| {
                for &item in &items[range] {
                    self.favorite_button(ui, item, None);
                }
            });
    }

    fn favorite_button(&mut self, ui: &mut Ui, item: FavoriteItemId, width: Option<f32>) {
        let library = Arc::clone(&self.favorites.library);
        let Some(name) = library.name(item) else {
            return;
        };
        ui.push_id(item, |ui| {
            let favorite = item.favorite().and_then(|id| library.favorite(id));
            let icon = favorite.map_or_else(
                || navigation_icon(NavigationIcon::FAVORITE_FOLDER),
                |f| self.favorite_icon(&f.address),
            );
            let icon = Image::new(icon).fit_to_exact_size(Vec2::splat(16.));
            let button = if width.is_none() && favorite.is_some() {
                Button::new((icon, name, Atom::grow()))
            } else {
                Button::new((icon, name))
            }
            .frame_when_inactive(false)
            .truncate();
            let button_width = width
                .map_or(ui.available_width(), |w| w - ui.spacing().item_spacing.x)
                .max(18.);
            let response = ui
                .allocate_ui_with_layout(
                    Vec2::new(button_width, 22.),
                    eframe::egui::Layout::left_to_right(eframe::egui::Align::Center),
                    |ui| {
                        let button = button.min_size(Vec2::new(button_width, 22.));
                        if let Some(folder) = item.folder().and_then(|id| library.folder(id)) {
                            let contents = |ui: &mut Ui| {
                                if folder.children.is_empty() {
                                    ui.weak("Empty folder");
                                }
                                self.favorite_menu_items(ui, &folder.children);
                                if let Some(id) = item.folder() {
                                    ui.separator();
                                    ui.menu_button("Folder actions", |ui| {
                                        self.favorite_item_menu(ui, item);
                                    });
                                    if id == FavoriteFolderId::Other {
                                        self.live_favorite_groups(ui);
                                    }
                                }
                            };
                            if width.is_none() {
                                SubMenuButton::from_button(button.right_text("›"))
                                    .ui(ui, contents)
                                    .0
                            } else {
                                MenuButton::from_button(button).ui(ui, contents).0
                            }
                        } else {
                            ui.add(button)
                        }
                    },
                )
                .inner;
            let tooltip = if let Some(f) = favorite {
                format!(
                    "{}\n{}\n{}",
                    name,
                    f.address.text().unwrap_or_default(),
                    self.favorite_scope_label(&f.address)
                )
            } else {
                name.to_owned()
            };
            let response = response.on_hover_text(tooltip);
            if let Some(id) = item.favorite() {
                self.favorite_link(ui, &response, id, width.is_none());
            }
            // MenuButton and Response::context_menu default to the same popup
            // ID. A primary click must not immediately close the folder.
            Popup::context_menu(&response)
                .id(response.id.with("favorite-context"))
                .show(|ui| self.favorite_item_menu(ui, item));
        });
    }

    pub(crate) fn favorite_link(
        &mut self,
        ui: &mut Ui,
        response: &Response,
        id: FavoriteId,
        in_menu: bool,
    ) {
        if response.clicked() || response.middle_clicked() {
            let disposition = if PortalTabOpen::opens_in_background(response) {
                NavigationDisposition::Background
            } else {
                NavigationDisposition::Current
            };
            self.submit_favorite(id, disposition);
            if in_menu {
                ui.close();
            }
        }
        PortalNavigationDrag::favorite(self, response, id);
    }

    pub(crate) fn favorite_item_menu(&mut self, ui: &mut Ui, item: FavoriteItemId) {
        let library = Arc::clone(&self.favorites.library);
        let editing = self.favorites.can_edit();
        if let Some(id) = item.favorite() {
            for (label, disposition) in [
                ("Open", NavigationDisposition::Current),
                ("Open in new tab", NavigationDisposition::Background),
                (
                    "Split right",
                    NavigationDisposition::Split(PortalSplitSide::Right),
                ),
                (
                    "Split down",
                    NavigationDisposition::Split(PortalSplitSide::Bottom),
                ),
                (
                    "Open in new window",
                    NavigationDisposition::Window(None, Vec2::new(1100., 760.)),
                ),
            ] {
                if ui.button(label).clicked() {
                    self.submit_favorite(id, disposition);
                    ui.close();
                }
            }
            if ui.button("Copy address").clicked()
                && let Some(favorite) = library.favorite(id)
                && let Ok(text) = favorite.address.text()
            {
                ui.ctx().copy_text(text);
                ui.close();
            }
            if ui
                .add_enabled(editing, Button::new("Edit favorite"))
                .clicked()
            {
                self.edit_favorite(id);
                ui.close();
            }
        }
        if let Some(folder) = item.folder() {
            self.favorite_open_menu(ui, folder);
        }
        if let Some(folder) = item.folder()
            && !item.is_root()
            && ui.add_enabled(editing, Button::new("Rename")).clicked()
        {
            self.favorite_folder_dialog(folder, true);
            ui.close();
        }
        if !item.is_root() {
            ui.separator();
            for (cut, label) in [(true, "Cut"), (false, "Copy")] {
                if ui.add_enabled(editing, Button::new(label)).clicked() {
                    self.favorites.clipboard = Some(FavoriteTransfer::new(self, vec![item], cut));
                    ui.close();
                }
            }
            if ui.add_enabled(editing, Button::new("Delete")).clicked() {
                self.remove_favorites(ui, vec![item]);
                ui.close();
            }
        }
        if let Some(folder) = item.folder().or_else(|| library.parent(item)) {
            self.favorite_menu_commands(ui, folder);
        }
    }

    pub(crate) fn favorite_menu_commands(&mut self, ui: &mut Ui, folder: FavoriteFolderId) {
        let enabled = self.favorites.can_edit();
        if ui
            .add_enabled(
                enabled && self.favorites.clipboard.is_some(),
                Button::new("Paste"),
            )
            .on_disabled_hover_text("Cut or copy an entry first")
            .clicked()
        {
            self.paste_favorites(ui, folder, None);
            ui.close();
        }
        if ui
            .add_enabled(
                enabled && self.can_favorite_current(),
                Button::new("Add this page to favorites").shortcut_text("Ctrl+D"),
            )
            .on_disabled_hover_text("Choose an available location to save")
            .clicked()
        {
            self.favorite_tab(self.tabs.active_id(), Some(folder));
            ui.close();
        }
        if ui.add_enabled(enabled, Button::new("Add folder")).clicked() {
            self.favorite_folder_dialog(folder, false);
            ui.close();
        }
        ui.separator();
        ui.checkbox(
            &mut self.favorites.preferences.bar_visible,
            "Show favorites bar    Ctrl+Shift+B",
        );
        ui.checkbox(
            &mut self.favorites.preferences.show_tab_groups,
            "Show tab groups",
        );
        if ui.button("Manage favorites").clicked() {
            self.navigate_current_tab(PortalTabTarget::Page(PortalPage::Favorites));
            ui.close();
        }
        if ui.button("Reload favorites").clicked() {
            self.favorites.reload = true;
            ui.close();
        }
    }

    pub(crate) fn paste_favorites(
        &mut self,
        ui: &Ui,
        folder: FavoriteFolderId,
        before: Option<FavoriteItemId>,
    ) {
        if let Some(transfer) = self.favorites.clipboard.clone() {
            transfer.apply(self, ui, folder, before, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_overflow_reserves_chevron_only_for_hidden_suffix() {
        assert_eq!(visible_prefix(&[62., 78., 81.], 221., 30.), 3);
        assert_eq!(visible_prefix(&[62., 78., 81.], 220., 30.), 2);
        assert_eq!(visible_prefix(&[62., 78., 81.], 170., 30.), 2);
        assert_eq!(visible_prefix(&[62., 78., 81.], 169., 30.), 1);
        assert_eq!(visible_prefix(&[190., 20.], 120., 30.), 0);
        assert_eq!(visible_prefix(&[], 0., 30.), 0);
    }
}
