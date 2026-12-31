use crate::app::MyApp;
use crate::background_load::launch_context;
use crate::background_load::receive;
use crate::favorite_dialog::FavoriteDialog;
use crate::favorite_transfer::FavoriteTransfer;
use crate::favorites_manager::FavoritesManager;
use crate::favorites_preferences::FavoritesPreferences;
use crate::notebook_return::NotebookReturn;
use crate::pending_navigation::PendingNavigation;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoritesLibrary;
use cloud_terrastodon_shell::FavoritesStore;
use eframe::egui::Context;
use eframe::egui::Ui;
use eyre::Result;
use eyre::WrapErr;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

// A worker reports the actual destination after creating a folder and
// saving an entry in a single transaction.
type FavoritesUpdate = (FavoritesLibrary, Option<FavoriteFolderId>);

/// One authoritative snapshot across all panes and windows. Serialize writes
/// and keep the last known good snapshot on errors, including stale revisions.
#[derive(Default)]
pub(crate) struct PortalFavorites {
    pub store: FavoritesStore,
    pub library: Arc<FavoritesLibrary>,
    pub preferences: FavoritesPreferences,
    pub navigation: HashMap<PortalTabId, PendingNavigation>,
    pub returns: HashMap<PortalTabId, NotebookReturn>,
    pub dialogs: HashMap<PortalWindowId, FavoriteDialog>,
    // A successful write closes only the editor that submitted it.
    pub saving_dialog: Option<PortalWindowId>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub reload: bool,
    pub ready: bool,
    pub clipboard: Option<FavoriteTransfer>,
    pub managers: HashMap<PortalTabId, FavoritesManager>,
    pub undo: Option<Arc<FavoritesLibrary>>,
    pub writing: bool,
    pub exporting: Option<Receiver<Result<()>>>,
    pub clear_cut: bool,
    loading_started: bool,
    focused: bool,
    pending: Option<Receiver<Result<FavoritesUpdate>>>,
}

impl PortalFavorites {
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.exporting.is_some()
    }
    pub fn can_edit(&self) -> bool {
        self.ready && !self.busy()
    }

    pub fn clear_transient(&mut self) {
        self.managers.clear();
        self.navigation.clear();
        self.returns.clear();
        self.dialogs.clear();
        self.saving_dialog = None;
        self.clipboard = None;
        self.undo = None;
        self.notice = None;
        self.error = None;
        self.pending = None;
        self.reload = true;
    }

    fn accept(&mut self, result: Result<FavoritesUpdate>) -> Result<()> {
        let write = std::mem::take(&mut self.writing);
        let clear_cut = std::mem::take(&mut self.clear_cut);
        let owner = self.saving_dialog.take();
        let (library, recent) = result?;
        if write {
            self.undo = Some(Arc::clone(&self.library));
            self.notice = Some("Favorites saved".into());
            if let Some(folder) = recent {
                self.preferences.remember(folder);
            }
            if clear_cut {
                self.clipboard = None;
            }
            if let Some(owner) = owner {
                self.dialogs.remove(&owner);
            }
        } else if self.library.revision() != library.revision() {
            self.undo = None;
            self.clipboard = None;
            self.notice = Some("Favorites reloaded".into());
        }
        self.library = Arc::new(library);
        self.ready = true;
        self.error = None;
        Ok(())
    }

    fn accept_export(&mut self, result: Result<()>) -> Result<()> {
        let owner = self.saving_dialog.take();
        result?;
        if let Some(owner) = owner {
            self.dialogs.remove(&owner);
        }
        self.notice = Some("Favorites exported".to_owned());
        self.error = None;
        Ok(())
    }

    pub fn drain(&mut self) -> Result<()> {
        if let Some(receiver) = self.exporting.take() {
            self.accept_export(
                receiver
                    .recv()
                    .wrap_err("Export worker stopped")
                    .and_then(|result| result),
            )?;
        }
        if self.writing
            && let Some(receiver) = self.pending.take()
        {
            return self.accept(
                receiver
                    .recv()
                    .wrap_err("Favorites worker stopped")
                    .and_then(|result| result),
            );
        }
        Ok(())
    }
}

impl MyApp {
    pub(crate) fn poll_favorites(&mut self, ui: &Ui) {
        let focused = ui.input(|i| i.focused);
        let favorites = &mut self.favorites;
        favorites
            .returns
            .retain(|tab, _| self.tabs.tab(*tab).is_some());
        favorites
            .navigation
            .retain(|tab, _| self.tabs.tab(*tab).is_some());
        favorites
            .managers
            .retain(|tab, _| self.tabs.tab(*tab).is_some());
        favorites
            .dialogs
            .retain(|owner, _| self.tabs.window(*owner).is_some());
        if focused && !favorites.focused {
            favorites.reload = true;
        }
        favorites.focused = focused;
        if let Some(result) = receive(&mut favorites.exporting)
            && let Err(error) = favorites.accept_export(result)
        {
            favorites.error = Some(format!("{error:#}"));
        }
        if let Some(result) = receive(&mut favorites.pending)
            && let Err(error) = favorites.accept(result)
        {
            favorites.error = Some(format!("{error:#}"));
        }
        if (!favorites.loading_started || favorites.reload) && !favorites.busy() {
            favorites.loading_started = true;
            favorites.reload = false;
            let store = self.favorites.store.clone();
            self.favorites.pending =
                Some(launch_context(ui.ctx(), move || Ok((store.load()?, None))));
        }
    }

    pub(crate) fn change_favorites(
        &mut self,
        ctx: &Context,
        change: impl FnOnce(&FavoritesLibrary) -> Result<FavoritesLibrary> + Send + 'static,
    ) {
        self.change_favorites_with_destination(ctx, move |library| Ok((change(library)?, None)));
    }

    pub(crate) fn change_favorites_with_destination(
        &mut self,
        ctx: &Context,
        change: impl FnOnce(&FavoritesLibrary) -> Result<FavoritesUpdate> + Send + 'static,
    ) {
        if !self.favorites.can_edit() {
            return;
        }
        let store = self.favorites.store.clone();
        let snapshot = Arc::clone(&self.favorites.library);
        self.favorites.error = None;
        self.favorites.writing = true;
        self.favorites.pending = Some(launch_context(ctx, move || {
            let (draft, destination) = change(&snapshot)?;
            Ok((store.commit(draft)?, destination))
        }));
        ctx.request_repaint();
    }
}
