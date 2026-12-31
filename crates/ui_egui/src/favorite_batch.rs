use crate::app::MyApp;
use crate::favorite_dialog::FavoriteDialog;
use crate::favorite_open_mode::FavoriteOpenMode;
use crate::navigation_disposition::NavigationDisposition;
use crate::navigation_visit::NavigationVisit;
use crate::pending_navigation::PendingNavigation;
use crate::portal_address_format::PortalAddressFormat;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window::PortalWindow;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::NavigationAddress;
use cloud_terrastodon_ui_shell::portal_tab_group_id::PortalTabGroupId;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::ViewportCommand;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::VecDeque;
use std::sync::Arc;

/// One foreground command checks a folder in order. Each lookup uses the
/// same scope choices as the omnibar. Only the owning window advances it.
pub(crate) struct FavoriteBatch {
    source: PortalTabId,
    generation: u64,
    account_generation: u64,
    epoch: u64,
    revision: u64,
    name: String,
    mode: FavoriteOpenMode,
    items: Vec<FavoriteId>,
    index: usize,
    pub pending: Option<PendingNavigation>,
    ready: VecDeque<(FavoriteId, NavigationVisit)>,
    skipped: Vec<String>,
    counts: BTreeMap<String, usize>,
    confirmed: bool,
    opened: usize,
    pane: Option<PortalPaneId>,
    group: Option<PortalTabGroupId>,
}

impl MyApp {
    pub(crate) fn favorite_open_menu(&mut self, ui: &mut Ui, folder: FavoriteFolderId) {
        let Some(info) = self.favorites.library.folder(folder) else {
            return;
        };
        let count = info
            .children
            .iter()
            .filter(|id| id.favorite().is_some())
            .count();
        for (mode, suffix) in [
            (FavoriteOpenMode::Background, ""),
            (FavoriteOpenMode::Window, " in new window"),
            (FavoriteOpenMode::Group, " in new tab group"),
        ] {
            if ui
                .add_enabled(
                    count != 0 && self.favorites.can_edit(),
                    Button::new(format!("Open all ({count}){suffix}")),
                )
                .on_disabled_hover_text(
                    "The folder needs at least one direct favorite. Subfolders are skipped.",
                )
                .clicked()
            {
                if let Some(batch) = FavoriteBatch::new(self, folder, mode) {
                    self.favorite_dialog(FavoriteDialog::OpenAll(Box::new(batch)));
                }
                ui.close();
                return;
            }
        }
    }

    pub(crate) fn live_favorite_groups(&mut self, ui: &mut Ui) {
        if !self.favorites.preferences.show_tab_groups {
            return;
        }
        let groups: Vec<_> = self
            .tabs
            .groups()
            .map(|group| (group.id, group.label().to_owned()))
            .collect();
        if groups.is_empty() {
            return;
        }
        ui.separator();
        ui.strong("Open tab groups");
        for (group, label) in groups {
            ui.push_id(group, |ui| {
                let members = self.tabs.group_members(group);
                ui.menu_button(format!("{} ({})", label, members.len()), |ui| {
                    for member in members {
                        if let Some(tab) = self.tabs.tab(member)
                            && ui
                                .push_id(member, |ui| ui.button(&tab.meta.title))
                                .inner
                                .clicked()
                        {
                            if self.tabs.group(group).is_some_and(|group| group.collapsed) {
                                self.tabs.toggle_group(group);
                            }
                            if self.select_tab_for_navigation(member)
                                && let Some(window) = self.tabs.tab_window(member)
                            {
                                ui.ctx().send_viewport_cmd_to(
                                    window.viewport_id(),
                                    ViewportCommand::Focus,
                                );
                            }
                            ui.close();
                        }
                    }
                });
            });
        }
    }
}

impl FavoriteBatch {
    fn new(app: &MyApp, folder: FavoriteFolderId, mode: FavoriteOpenMode) -> Option<Self> {
        let info = app.favorites.library.folder(folder)?;
        let items: Vec<_> = info
            .children
            .iter()
            .filter_map(|id| id.favorite())
            .collect();
        if items.is_empty() {
            return None;
        }
        Some(Self {
            source: app.tabs.active_id(),
            generation: app.tabs.active_meta().generation,
            account_generation: app.azure.account_generation,
            epoch: app.demo_workspace_epoch,
            revision: app.favorites.library.revision(),
            name: info.name.clone(),
            mode,
            items,
            index: 0,
            pending: None,
            ready: VecDeque::new(),
            skipped: Vec::new(),
            counts: BTreeMap::new(),
            confirmed: false,
            opened: 0,
            pane: None,
            group: None,
        })
    }

    fn valid(&self, app: &MyApp) -> bool {
        self.source == app.tabs.active_id()
            && self.generation == app.tabs.active_meta().generation
            && self.account_generation == app.azure.account_generation
            && self.epoch == app.demo_workspace_epoch
            && self.revision == app.favorites.library.revision()
    }

    fn preflight(&mut self, app: &mut MyApp, ui: &mut Ui) {
        let library = Arc::clone(&app.favorites.library);
        for _ in 0..16 {
            let Some(&id) = self.items.get(self.index) else {
                return;
            };
            let Some(entry) = library.favorite(id) else {
                self.skipped.push(format!("{id} was removed"));
                self.index += 1;
                continue;
            };
            if self.pending.is_none() {
                if matches!(entry.address, NavigationAddress::Portal(_))
                    && app.location_accounts(&entry.address).is_empty()
                {
                    self.skipped
                        .push(format!("{} · No eligible account", entry.name));
                    self.index += 1;
                    continue;
                }
                self.pending = PendingNavigation::new(
                    app,
                    entry.address.clone(),
                    NavigationDisposition::Background,
                    None,
                );
            }
            let Some(pending) = self.pending.as_mut() else {
                return;
            };
            let resolved = ui.push_id(id, |ui| pending.resolve(app, ui)).inner;
            match resolved {
                Ok(Some(visit)) => {
                    let scope = visit
                        .authentication
                        .map(|scope| scope.to_string())
                        .unwrap_or_else(|| "This workspace".to_owned());
                    *self.counts.entry(scope).or_default() += 1;
                    self.ready.push_back((id, visit));
                }
                Ok(None) => {
                    ui.strong(&entry.name);
                    if let Ok(text) = entry.address.text() {
                        ui.label(text);
                    }
                    if !ui.button("Skip this location").clicked() {
                        return;
                    }
                    self.skipped.push(format!("{} · Skipped", entry.name));
                }
                Err(error) => self.skipped.push(format!("{} · {error}", entry.name)),
            }
            self.index += 1;
            self.pending = None;
        }
        ui.ctx().request_repaint();
    }

    fn needs_review(&self) -> bool {
        self.items.len() > 10 || !self.skipped.is_empty()
    }

    fn open(&mut self, app: &mut MyApp, ui: &Ui, visit: NavigationVisit) -> Result<()> {
        visit.check(app)?;
        let source_window = app.tabs.active_window();
        let target = visit.target.clone();
        let configure = |app: &mut MyApp, tab: PortalTabId| {
            visit.seed(app, tab);
            let format = if visit.origin.is_some() {
                PortalAddressFormat::PortalUrl
            } else {
                PortalAddressFormat::Cli
            };
            ui.ctx()
                .data_mut(|data| data.insert_temp(Id::new(("open-address-format", tab)), format));
        };
        if self.mode == FavoriteOpenMode::Window && self.pane.is_none() {
            let tab = app.open_new_window_tab_with(
                target,
                None,
                PortalWindow::DEFAULT_SECONDARY_SIZE,
                Some(self.source),
                configure,
            );
            self.pane = app.tabs.tab(tab).map(|tab| tab.pane);
            app.tabs.set_active_window_for_render(source_window);
            app.sync_azure_content();
            ensure!(self.pane.is_some(), "The new window closed");
        } else {
            let pane = self.pane.unwrap_or_else(|| app.tabs.active_pane());
            ensure!(
                app.tabs.pane_window(pane).is_some(),
                "Destination pane closed"
            );
            if let Some(group) = self.group {
                ensure!(
                    app.tabs.group_pane(group) == Some(pane),
                    "The new tab group moved or closed"
                );
            }
            let tab = app.open_background_tab_in_pane_with(target, pane, configure);
            if let Some(index) = app.tabs.index_of(tab) {
                app.tabs.keep_open(index);
            }
            if self.mode == FavoriteOpenMode::Group {
                if let Some(group) = self.group {
                    app.tabs.move_tab_to_group(tab, group);
                } else {
                    self.group = Some(
                        app.tabs
                            .start_named_group(tab, self.name.clone())
                            .ok_or_else(|| eyre!("Could not create the tab group"))?,
                    );
                }
            }
        }
        Ok(())
    }

    fn dispatch(&mut self, app: &mut MyApp, ui: &Ui) {
        for _ in 0..3 {
            let Some((id, visit)) = self.ready.pop_front() else {
                break;
            };
            match self.open(app, ui, visit) {
                Ok(()) => self.opened += 1,
                Err(error) => self.skipped.push(format!(
                    "{} · {error}",
                    app.favorites.library.name(id.into()).unwrap_or_default()
                )),
            }
        }
        ui.ctx().request_repaint();
    }

    pub fn show(&mut self, app: &mut MyApp, ui: &mut Ui) -> bool {
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            return true;
        }
        ui.set_max_width((ui.ctx().content_rect().width() - 48.).clamp(1., 550.));
        ui.heading(format!(
            "Open {} favorites from {}",
            self.items.len(),
            self.name
        ));
        if !self.valid(app) {
            app.favorites.error = Some(format!(
                "The tab, account or favorites changed. Stopped after {} tabs.",
                self.opened
            ));
            return true;
        }
        if self.index < self.items.len() {
            self.preflight(app, ui);
            if self.index < self.items.len() {
                ui.label(format!("Checked {} of {}", self.index, self.items.len()));
                return ui.button("Cancel").clicked();
            }
        }
        if !self.confirmed && self.needs_review() {
            ui.label(format!(
                "{} available · {} skipped",
                self.ready.len(),
                self.skipped.len()
            ));
            ScrollArea::vertical()
                .max_height(ui.ctx().content_rect().height() * 0.45)
                .show(ui, |ui| {
                    for (scope, count) in &self.counts {
                        ui.label(format!("{count} · {scope}"));
                    }
                    for reason in &self.skipped {
                        ui.colored_label(ui.visuals().warn_fg_color, reason);
                    }
                });
            if ui.button("Cancel").clicked() {
                return true;
            }
            if !ui
                .add_enabled(
                    !self.ready.is_empty(),
                    Button::new(format!("Open {} available", self.ready.len())),
                )
                .clicked()
            {
                return false;
            }
        }
        self.confirmed = true;
        if !self.ready.is_empty() {
            ui.label(format!(
                "Opened {} · {} remaining",
                self.opened,
                self.ready.len()
            ));
            if ui.button("Cancel remaining").clicked() {
                return true;
            }
            self.dispatch(app, ui);
        }
        if !self.ready.is_empty() {
            return false;
        }
        if self.skipped.is_empty() {
            app.favorites.notice = Some(format!("Opened {} favorites", self.opened));
            true
        } else {
            ui.label(format!(
                "Opened {} · {} skipped",
                self.opened,
                self.skipped.len()
            ));
            ScrollArea::vertical()
                .id_salt("open-failures")
                .max_height(200.)
                .show(ui, |ui| {
                    for reason in &self.skipped {
                        ui.label(reason);
                    }
                });
            ui.button("Done").clicked()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::favorites_tests::supply_projects;
    use crate::favorites_tests::workspace;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use eframe::egui::Context;
    use eframe::egui::RawInput;
    use teamy_cancellation::CancellationToken;
    use uuid::Uuid;

    #[tokio::test]
    async fn favorites_batch_preflights_mixed_scopes_and_only_opens_in_the_chosen_container()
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
                let active = app.tabs.active_id();
                supply_projects(&mut app)?;
                let first = app.azure.authentication.unwrap();
                let second = app.account_picker.catalogue.as_ref().unwrap().accounts[1]
                    .azure_bearer_selection(AuthSource::AzureCli)?;
                let mut unavailable = second;
                unavailable.account_id = Uuid::new_v4().to_string().parse()?;
                let (draft, folder) = app
                    .favorites
                    .library
                    .add_folder(FavoriteFolderId::Bar, "Reviews")?;
                let (draft, nested) = draft.add_folder(folder, "Not included")?;
                let (draft, _) = draft.add(nested, "Local", NavigationAddress::Notebooks)?;
                let (draft, _) = draft.add(
                    folder,
                    "Work",
                    "https://dev.azure.com/example/Platform/_workitems/edit/42".parse()?,
                )?;
                let (draft, _) = draft.add(
                    folder,
                    "Second",
                    NavigationAddress::Groups {
                        authentication: second,
                    },
                )?;
                let (draft, _) = draft.add(
                    folder,
                    "Unavailable",
                    NavigationAddress::Groups {
                        authentication: unavailable,
                    },
                )?;
                let (draft, _) = draft.add(folder, "Books", NavigationAddress::Notebooks)?;
                let (draft, _) = draft.add(folder, "More", NavigationAddress::Organizations)?;
                app.favorites.library = Arc::new(app.favorites.store.commit(draft)?);
                let ctx = Context::default();
                let original = app.favorites.library.encode()?;
                for mode in [
                    FavoriteOpenMode::Background,
                    FavoriteOpenMode::Window,
                    FavoriteOpenMode::Group,
                ] {
                    let mut batch = FavoriteBatch::new(&app, folder, mode).unwrap();
                    let before = app.tabs.iter().count();
                    let windows = app.tabs.windows().len();
                    let groups = app.tabs.groups().count();
                    ctx.run_ui(RawInput::default(), |ui| {
                        batch.preflight(&mut app, ui);
                    })
                    .textures_delta
                    .clear();
                    assert_eq!(batch.items.len(), 5);
                    assert!(batch.needs_review());
                    assert_eq!(batch.ready.len(), 4);
                    assert_eq!(batch.skipped.len(), 1);
                    assert_eq!(batch.counts.len(), 3);
                    assert_eq!(app.tabs.iter().count(), before);
                    assert_eq!(app.tabs.groups().count(), groups);
                    assert_eq!(app.tabs.windows().len(), windows);
                    let expected = batch
                        .ready
                        .iter()
                        .map(|(_, v)| v.target.clone())
                        .collect::<Vec<_>>();
                    for remaining in [1, 0] {
                        ctx.run_ui(RawInput::default(), |ui| batch.dispatch(&mut app, ui))
                            .textures_delta
                            .clear();
                        assert_eq!(batch.ready.len(), remaining);
                        assert_eq!(app.tabs.active_id(), active);
                        assert!(batch.valid(&app));
                    }
                    assert_eq!(batch.opened, 4);
                    assert_eq!(app.tabs.iter().count(), before + 4);
                    assert_eq!(
                        app.tabs.windows().len(),
                        windows + usize::from(mode == FavoriteOpenMode::Window)
                    );
                    assert_eq!(
                        app.tabs.groups().count(),
                        groups + usize::from(mode == FavoriteOpenMode::Group)
                    );
                    let added: Vec<_> = app
                        .tabs
                        .iter()
                        .skip(before)
                        .map(|(_, tab, _)| tab.id)
                        .collect();
                    for (&tab, route) in added.iter().zip(&expected) {
                        assert_eq!(app.tabs.tab(tab).unwrap().target(), route);
                        if let Some(pane) = batch.pane {
                            assert_eq!(app.tabs.tab(tab).unwrap().pane, pane);
                        }
                    }
                    assert_eq!(
                        app.navigation_scope_for(added[0], &expected[0]),
                        Some(AzureDevOpsAuthSelection::Bearer(first))
                    );
                    assert_eq!(
                        app.navigation_scope_for(added[1], &expected[1]),
                        Some(second.into())
                    );
                    if let Some(group) = batch.group {
                        assert_eq!(app.tabs.group_members(group), added);
                        assert_eq!(app.tabs.group(group).unwrap().label(), "Reviews");
                        app.tabs.set_group_name(group, "Renamed".into());
                        assert_eq!(app.tabs.groups().next().unwrap().label(), "Renamed");
                        app.tabs.close_tabs(&added);
                        assert!(app.tabs.group(group).is_none());
                    }
                }
                let mut batch = FavoriteBatch::new(&app, nested, FavoriteOpenMode::Group).unwrap();
                ctx.run_ui(RawInput::default(), |ui| {
                    batch.preflight(&mut app, ui);
                    batch.dispatch(&mut app, ui);
                })
                .textures_delta
                .clear();
                assert_eq!(app.tabs.group_members(batch.group.unwrap()).len(), 1);
                assert_eq!(app.favorites.library.encode()?, original);
                let before = app.tabs.iter().count();
                let mut batch =
                    FavoriteBatch::new(&app, folder, FavoriteOpenMode::Background).unwrap();
                ctx.run_ui(RawInput::default(), |ui| {
                    batch.preflight(&mut app, ui);
                    batch.dispatch(&mut app, ui);
                })
                .textures_delta
                .clear();
                drop(batch);
                assert_eq!(app.tabs.iter().count(), before + 3);
                assert_eq!(app.tabs.active_id(), active);
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn favorites_large_batches_wait_for_consent_and_skip_deleted_notebooks() -> Result<()> {
        use cloud_terrastodon_execution::ExecutionOrigin;
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use std::time::Duration;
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
                let bar = FavoriteFolderId::Bar;
                let mut draft = app.favorites.library.as_ref().clone();
                let mut last = None;
                for index in 0..11 {
                    let book = app
                        .notebooks
                        .store()
                        .create(format!("Review {index}"), ExecutionOrigin::User)?;
                    draft = draft
                        .add(
                            bar,
                            &book.title,
                            NavigationAddress::Notebook {
                                notebook: book.id,
                                view: None,
                            },
                        )?
                        .0;
                    last = Some(book);
                }
                app.favorites.library = Arc::new(app.favorites.store.commit(draft)?);
                let count = app.tabs.len();
                let review = async |app: &mut MyApp| {
                    let mut batch = FavoriteBatch::new(app, bar, FavoriteOpenMode::Window).unwrap();
                    tokio::time::timeout(Duration::from_secs(10), async {
                        while batch.index < batch.items.len() {
                            ctx.run_ui(RawInput::default(), |ui| {
                                assert!(!batch.show(app, ui));
                            })
                            .textures_delta
                            .clear();
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                    })
                    .await
                    .unwrap();
                    assert!(batch.needs_review() && !batch.confirmed);
                    assert_eq!(app.tabs.len(), count);
                    assert!(app.notebooks.open.is_empty());
                    batch
                };
                let batch = review(&mut app).await;
                assert_eq!(batch.ready.len(), 11);
                assert!(batch.skipped.is_empty());
                drop(batch);
                let book = last.unwrap();
                app.notebooks.store().delete(book.id, book.revision)?;
                let mut batch = review(&mut app).await;
                assert_eq!(batch.ready.len(), 10);
                assert!(batch.skipped[0].contains(&book.title));
                batch.confirmed = true;
                let escape = Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    modifiers: Modifiers::NONE,
                    pressed: true,
                    repeat: false,
                };
                ctx.run_ui(
                    RawInput {
                        events: vec![escape],
                        ..Default::default()
                    },
                    |ui| assert!(batch.show(&mut app, ui)),
                )
                .textures_delta
                .clear();
                assert_eq!(app.tabs.len(), count);
                assert!(batch.pane.is_none());
                eyre::Ok(())
            })
            .await
    }
}
