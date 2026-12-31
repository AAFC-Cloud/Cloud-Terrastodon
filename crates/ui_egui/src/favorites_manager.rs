use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::favorite_folder_tree::FavoriteFolderTree;
use crate::favorite_row_renderer::FavoriteRowRenderer;
use crate::favorite_transfer::FavoriteTransfer;
use crate::navigation_disposition::NavigationDisposition;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteItemId;
use cloud_terrastodon_shell::FavoriteRow;
use cloud_terrastodon_ui_shell::portal_shell::consume_exact_shortcut;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modifiers;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::Result;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

/// Each manager tab owns its navigation and selection. Only the immutable
/// library and the workspace's cut/copy operation are shared between tabs.
#[derive(Default)]
pub(crate) struct FavoritesManager {
    tree: FavoriteFolderTree,
    folder: Option<FavoriteFolderId>,
    search: String,
    query: Option<(u64, Option<FavoriteFolderId>, String)>,
    loading: Option<Receiver<Result<Vec<FavoriteRow>>>>,
    rows: Vec<FavoriteRow>,
    checked: HashMap<Id, bool>,
    order: Vec<FavoriteItemId>,
    cursor: Option<FavoriteItemId>,
    reveal: Option<usize>,
    reorder: bool,
}

impl MyApp {
    pub(crate) fn show_favorites_manager(&mut self, ui: &mut Ui) {
        let tab = self.tabs.active_id();
        let id = Id::new(("favorites-manager", self.demo_workspace_epoch, tab));
        let mut manager = self.favorites.managers.remove(&tab).unwrap_or_default();
        ui.push_id(id, |ui| {
            Frame::new()
                .inner_margin(10)
                .show(ui, |ui| manager.show(self, ui, id));
        });
        self.favorites.managers.insert(tab, manager);
    }

    pub(crate) fn favorite_manager_shortcuts(&mut self, ui: &Ui) {
        if !matches!(
            self.tabs.active(),
            PortalTabTarget::Page(PortalPage::Favorites)
        ) || self
            .favorites
            .dialogs
            .contains_key(&self.tabs.active_window())
            || ui.ctx().egui_wants_keyboard_input()
            || ui.memory(|memory| memory.top_modal_layer().is_some())
        {
            return;
        }
        let tab = self.tabs.active_id();
        if let Some(mut manager) = self.favorites.managers.remove(&tab) {
            let id = Id::new(("favorites-manager", self.demo_workspace_epoch, tab));
            manager.shortcuts(self, ui, id);
            self.favorites.managers.insert(tab, manager);
        }
    }
}

impl FavoritesManager {
    fn folder(&self) -> FavoriteFolderId {
        self.folder.unwrap_or(FavoriteFolderId::Bar)
    }

    fn enter(&mut self, folder: FavoriteFolderId) {
        self.folder = Some(folder);
        self.search.clear();
        self.checked.clear();
        self.cursor = None;
        self.reveal = None;
        self.order.clear();
        self.reorder = false;
    }

    fn selected(&self, id: Id) -> Vec<FavoriteItemId> {
        self.order
            .iter()
            .copied()
            .filter(|item| self.checked.get(&id.with(item)) == Some(&true))
            .collect()
    }

    fn shortcuts(&mut self, app: &mut MyApp, ui: &Ui, id: Id) {
        let library = Arc::clone(&app.favorites.library);
        if self.loading.is_some()
            || self
                .query
                .as_ref()
                .is_none_or(|(revision, _, _)| *revision != library.revision())
        {
            return;
        }
        let key = |modifiers, key| {
            ui.input_mut(|input| {
                consume_exact_shortcut(input, &KeyboardShortcut::new(modifiers, key))
            })
        };
        let plain = |k| key(Modifiers::NONE, k);
        let ctrl = |k| key(Modifiers::CTRL, k);
        let folder = self.folder();
        let selected = self.selected(id);
        if plain(Key::Escape) {
            if !selected.is_empty() {
                self.checked.clear();
                self.cursor = None;
            } else if !self.search.is_empty() {
                self.search.clear();
            } else if let Some(parent) = library.parent(folder.into()) {
                self.enter(parent);
            }
            return;
        }
        let down = plain(Key::ArrowDown);
        if down || plain(Key::ArrowUp) {
            if self.order.is_empty() {
                return;
            }
            let position = self
                .cursor
                .or_else(|| selected.last().copied())
                .and_then(|item| self.order.iter().position(|other| *other == item));
            let last = self.order.len() - 1;
            let index = if down {
                position.map_or(0, |i| (i + 1).min(last))
            } else {
                position.map_or(last, |i| i.saturating_sub(1))
            };
            let item = self.order[index];
            self.checked.clear();
            self.checked.insert(id.with(item), true);
            self.cursor = Some(item);
            self.reveal = Some(index);
            return;
        }
        if plain(Key::Enter) {
            if let [item] = selected.as_slice() {
                if let Some(folder) = item.folder() {
                    self.enter(folder);
                } else if let Some(favorite) = item.favorite() {
                    app.submit_favorite(favorite, NavigationDisposition::Current);
                }
            }
            return;
        }
        if ctrl(Key::A) {
            self.checked = self
                .order
                .iter()
                .map(|item| (id.with(item), true))
                .collect();
            return;
        }
        if !app.favorites.can_edit() {
            return;
        }
        // Native integrations may translate the keyboard event to a clipboard
        // event. Only use the gesture, never the clipboard's text.
        let (cut, copy, paste) = ui.input(|input| {
            (
                input.events.iter().any(|event| matches!(event, Event::Cut)),
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Copy)),
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Paste(_))),
            )
        });
        if ctrl(Key::V) || paste {
            app.paste_favorites(ui, folder, None);
            return;
        }
        if selected.is_empty() {
            return;
        }
        let cut = ctrl(Key::X) || cut;
        if cut || ctrl(Key::C) || copy {
            app.favorites.clipboard = Some(FavoriteTransfer::new(app, selected, cut));
        } else if plain(Key::Delete) {
            app.remove_favorites(ui, selected);
        } else if let [item] = selected.as_slice() {
            if plain(Key::F2) {
                if let Some(id) = item.favorite() {
                    app.edit_favorite(id);
                } else if let Some(folder) = item.folder() {
                    app.favorite_folder_dialog(folder, true);
                }
            } else if self.reorder
                && let Some(index) = self.order.iter().position(|i| i == item)
            {
                let before = if ctrl(Key::ArrowUp) && index > 0 {
                    Some(self.order[index - 1])
                } else if ctrl(Key::ArrowDown) && index + 1 < self.order.len() {
                    self.order.get(index + 2).copied()
                } else {
                    return;
                };
                FavoriteTransfer::new(app, selected, true).apply(app, ui, folder, before, false);
            }
        }
    }

    fn show(&mut self, app: &mut MyApp, ui: &mut Ui, id: Id) {
        let library = Arc::clone(&app.favorites.library);
        if library.folder(self.folder()).is_none() {
            self.enter(FavoriteFolderId::Bar);
        }
        if ui.available_width() < 580. {
            self.search_box(ui);
            ComboBox::from_id_salt("folders")
                .selected_text(library.path(self.folder()))
                .show_ui(ui, |ui| {
                    if let Some(picked) =
                        self.tree
                            .show(ui, &library, Some(self.folder()), 240., Some(app))
                    {
                        self.enter(picked);
                        ui.close();
                    }
                });
            self.contents(app, ui, id);
        } else {
            ui.horizontal_top(|ui| {
                let width = (ui.available_width() * 0.24).clamp(185., 305.);
                ui.allocate_ui_with_layout(
                    Vec2::new(width, ui.available_height()),
                    eframe::egui::Layout::top_down(eframe::egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        ui.heading("Favorites");
                        self.search_box(ui);
                        if let Some(picked) = self.tree.show(
                            ui,
                            &library,
                            Some(self.folder()),
                            ui.available_height(),
                            Some(app),
                        ) {
                            self.enter(picked);
                        }
                    },
                );
                ui.separator();
                ui.vertical(|ui| self.contents(app, ui, id));
            });
        }
    }

    fn search_box(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 28.).max(1.);
            ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("Search favorites")
                    .desired_width(width),
            );
            if !self.search.is_empty()
                && ui.small_button("×").on_hover_text("Clear search").clicked()
            {
                self.search.clear();
            }
        });
    }

    fn contents(&mut self, app: &mut MyApp, ui: &mut Ui, id: Id) {
        let library = Arc::clone(&app.favorites.library);
        let folder = self.folder();
        let searching = !self.search.trim().is_empty();
        let editing = app.favorites.can_edit();
        let query = (
            library.revision(),
            (!searching).then_some(folder),
            self.search.trim().to_owned(),
        );
        if self.query.as_ref() != Some(&query) {
            if self
                .query
                .as_ref()
                .is_none_or(|last| last.1 != query.1 || last.2 != query.2)
            {
                self.checked.clear();
                self.cursor = None;
            }
            self.rows.clear();
            self.order.clear();
            self.reorder = false;
            self.query = Some(query.clone());
            let snapshot = Arc::clone(&library);
            self.loading = Some(launch(ui, move || {
                let mut rows = snapshot.list(query.1, &query.2)?;
                rows.retain(|row| !row.id.is_root());
                Ok(rows)
            }));
        }
        if let Some(result) = receive(&mut self.loading) {
            match result {
                Ok(rows) => self.rows = rows,
                Err(error) => app.favorites.error = Some(format!("{error:#}")),
            }
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(parent) = library.parent(folder.into())
                && ui.button("↑").on_hover_text("Up one folder").clicked()
            {
                self.enter(parent);
            }
            ui.heading(if searching {
                "Search results"
            } else {
                library.name(folder.into()).unwrap_or_default()
            });
            if ui
                .add_enabled(editing, Button::new("Add favorite"))
                .clicked()
            {
                app.new_favorite(String::new(), None, Some(folder), None);
            }
            if ui.add_enabled(editing, Button::new("Add folder")).clicked() {
                app.favorite_folder_dialog(folder, false);
            }
            ui.menu_button("…", |ui| {
                app.favorite_open_menu(ui, folder);
                ui.separator();
                app.favorite_organize_menu(ui, folder);
                ui.separator();
                app.favorite_menu_commands(ui, folder);
                app.live_favorite_groups(ui);
            })
            .response
            .on_hover_text("Manage this folder");
        });
        let selected = self.selected(id);
        if !selected.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} selected", selected.len()));
                for (cut, label) in [(true, "Cut"), (false, "Copy")] {
                    if ui.add_enabled(editing, Button::new(label)).clicked() {
                        app.favorites.clipboard =
                            Some(FavoriteTransfer::new(app, selected.clone(), cut));
                    }
                }
                if ui.add_enabled(editing, Button::new("Delete")).clicked() {
                    app.remove_favorites(ui, selected.clone());
                }
                if ui.button("Clear selection").clicked() {
                    self.checked.clear();
                }
            });
        }
        if self.loading.is_some() {
            ui.spinner();
            return;
        }
        if self.rows.is_empty() {
            ui.weak(if searching {
                "No favorites found"
            } else {
                "This folder is empty"
            });
            return;
        }
        let width = ui.available_width();
        let compact = width < 530.;
        let name = ReflectedTableColumn::new("Name", "name").with_width(if compact {
            (width - 154.).max(140.)
        } else {
            (width * 0.26).clamp(160., 255.)
        });
        let mut address = ReflectedTableColumn::new("Address", "address")
            .with_width((width * 0.33).clamp(130., 340.));
        let mut account = ReflectedTableColumn::new("Account", "scope")
            .with_width((width * 0.21).clamp(112., 210.))
            .groupable();
        let mut path = ReflectedTableColumn::new("Folder", "path")
            .with_width(171.)
            .groupable();
        if compact {
            address = address.hidden_by_default();
            account = account.hidden_by_default();
        }
        if !searching {
            path = path.hidden_by_default();
        }
        let columns = [
            name,
            address,
            account,
            path,
            ReflectedTableColumn::new("Actions", "id")
                .with_key("actions")
                .with_width(79.),
            ReflectedTableColumn::new("Format", "format")
                .with_width(95.)
                .groupable()
                .hidden_by_default(),
        ];
        let mut renderer = FavoriteRowRenderer {
            app,
            picked: None,
            selected: &selected,
            allow_reorder: !searching,
            order: &mut self.order,
            total: self.rows.len(),
        };
        let mut table = ReflectedTable::new(id, &columns)
            .initially_unsorted()
            .with_row_height(29.)
            .without_search();
        if let Some(index) = self.reveal.take() {
            table = table.reveal_row(index);
        }
        table.show_explorable_with_cells(
            ui,
            self.rows.iter(),
            |row| id.with(row.id),
            &mut self.checked,
            &mut renderer,
        );
        self.reorder = renderer.allow_reorder;
        if let Some(folder) = renderer.picked {
            self.enter(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::favorite_dialog::FavoriteDialog;
    use crate::favorites_tests::workspace;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_shell::NavigationAddress;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::ViewportId;
    use eframe::egui::ViewportInfo;
    use eframe::egui::Visuals;
    use std::time::Duration;
    use teamy_cancellation::CancellationToken;

    fn frame(
        app: &mut MyApp,
        ctx: &Context,
        width: f32,
        scale: f32,
        events: Vec<Event>,
    ) -> Vec<String> {
        let mut input = RawInput {
            focused: true,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 630.))),
            events,
            ..Default::default()
        };
        input.viewports.insert(
            ViewportId::ROOT,
            ViewportInfo {
                native_pixels_per_point: Some(scale),
                ..Default::default()
            },
        );
        let mut frame = ctx.run_ui(input, |ui| {
            app.favorite_manager_shortcuts(ui);
            app.portal_browser_toolbar(ui, true);
            app.show_favorites_manager(ui);
            app.show_favorites_dialog(ui, app.tabs.active_window());
        });
        frame.textures_delta.clear();
        let labels: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            !labels.iter().any(|s| s.contains("use of widget ID")),
            "{labels:?}"
        );
        labels
    }

    async fn loaded_frame(app: &mut MyApp, ctx: &Context, width: f32, scale: f32) -> Vec<String> {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let labels = frame(app, ctx, width, scale, Vec::new());
                if app.favorites.managers[&app.tabs.active_id()]
                    .loading
                    .is_none()
                {
                    return labels;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn favorites_manager_search_reorder_keyboard_and_drafts_keep_stable_identities()
    -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let dir = tempfile::tempdir()?;
                let mut app = workspace(dir.path(), &executor)?;
                let ctx = Context::default();
                ctx.options_mut(|options| options.warn_on_id_clash = true);
                egui_extras::install_image_loaders(&ctx);
                let bar = FavoriteFolderId::Bar;
                let other = FavoriteFolderId::Other;
                let (draft, folder) = app.favorites.library.add_folder(bar, "Reviews")?;
                let (draft, book) = draft.add(bar, "Notebooks", NavigationAddress::Notebooks)?;
                let (draft, _) = draft.add(
                    folder,
                    "Team reviews",
                    NavigationAddress::Groups {
                        authentication: app.azure.authentication.unwrap(),
                    },
                )?;
                let (draft, _) = draft.add(
                    other,
                    "Work item 42",
                    "https://dev.azure.com/example/Platform/_workitems/edit/42".parse()?,
                )?;
                let (draft, _) = draft.add(
                    bar,
                    &"Long title ".repeat(60),
                    NavigationAddress::Organizations,
                )?;
                app.favorites.library = Arc::new(app.favorites.store.commit(draft)?);
                app.navigate_tab(PortalTabTarget::Page(PortalPage::Favorites));
                let tab = app.tabs.active_id();
                let id = Id::new(("favorites-manager", app.demo_workspace_epoch, tab));
                for (width, scale, dark) in [(1280., 1., false), (352., 1.75, true)] {
                    ctx.set_visuals(if dark {
                        Visuals::dark()
                    } else {
                        Visuals::light()
                    });
                    let labels = loaded_frame(&mut app, &ctx, width, scale).await;
                    assert!(labels.iter().any(|s| s == "Add folder"), "{labels:?}");
                    assert!(labels.iter().any(|s| s == "Reviews"), "{labels:?}");
                    assert_eq!(app.favorites.managers[&tab].order.len(), 3);
                }
                let key = |app: &mut MyApp, key, modifiers| {
                    frame(
                        app,
                        &ctx,
                        1280.,
                        1.,
                        [true, false]
                            .map(|pressed| Event::Key {
                                key,
                                physical_key: None,
                                modifiers,
                                pressed,
                                repeat: false,
                            })
                            .into(),
                    )
                };
                key(&mut app, Key::ArrowDown, Modifiers::NONE);
                key(&mut app, Key::ArrowDown, Modifiers::NONE);
                assert_eq!(app.favorites.managers[&tab].selected(id), [book.into()]);
                key(&mut app, Key::ArrowUp, Modifiers::CTRL);
                app.favorites.drain()?;
                loaded_frame(&mut app, &ctx, 1280., 1.).await;
                assert_eq!(
                    app.favorites.library.folder(bar).unwrap().children[0],
                    book.into()
                );
                assert_eq!(app.favorites.managers[&tab].selected(id), [book.into()]);
                key(&mut app, Key::F2, Modifiers::NONE);
                assert!(matches!(
                    app.favorites.dialogs.get(&app.tabs.active_window()),
                    Some(FavoriteDialog::Edit(editor)) if editor.id == Some(book)
                ));
                app.favorites.dialogs.clear();
                app.favorites.managers.get_mut(&tab).unwrap().search = "platform".into();
                loaded_frame(&mut app, &ctx, 1280., 1.).await;
                let manager = &app.favorites.managers[&tab];
                assert_eq!(manager.rows.len(), 1);
                assert_eq!(manager.rows[0].name, "Work item 42");
                assert!(!manager.reorder);
                assert!(manager.selected(id).is_empty());
                let other_tab = app.open_pane_tab_with(
                    PortalTabTarget::Page(PortalPage::Favorites),
                    app.tabs.active_pane(),
                    None,
                    |_, _| {},
                );
                loaded_frame(&mut app, &ctx, 1280., 1.).await;
                assert_eq!(app.favorites.managers[&other_tab].rows.len(), 3);
                assert_eq!(app.favorites.managers[&tab].search, "platform");
                app.select_tab_for_navigation(tab);
                app.favorites.managers.get_mut(&tab).unwrap().search.clear();
                loaded_frame(&mut app, &ctx, 1280., 1.).await;
                assert_eq!(app.favorites.managers[&tab].folder(), bar);
                let transfer = FavoriteTransfer::new(&app, vec![book.into()], true);
                app.favorites.clipboard = Some(transfer);
                let external = app
                    .favorites
                    .store
                    .load()?
                    .rename_folder(folder, "Other reviews")?;
                let external = app.favorites.store.commit(external)?;
                ctx.run_ui(RawInput::default(), |ui| {
                    app.paste_favorites(ui, other, None)
                })
                .textures_delta
                .clear();
                assert!(app.favorites.drain().is_err());
                assert!(app.favorites.clipboard.is_some());
                assert_eq!(app.favorites.store.load()?.encode()?, external.encode()?);
                eyre::Ok(())
            })
            .await
    }
}
