use crate::app::MyApp;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteItemId;
use eframe::egui::Response;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eyre::ensure;

/// One workspace-bound internal clipboard or reorder gesture. Only a
/// successful paste consumes a cut. It never reads or writes the OS clipboard.
#[derive(Clone)]
pub(crate) struct FavoriteTransfer {
    epoch: u64,
    revision: u64,
    items: Vec<FavoriteItemId>,
    cut: bool,
}

impl FavoriteTransfer {
    pub fn new(app: &MyApp, items: Vec<FavoriteItemId>, cut: bool) -> Self {
        Self {
            epoch: app.demo_workspace_epoch,
            revision: app.favorites.library.revision(),
            items,
            cut,
        }
    }

    pub fn apply(
        self,
        app: &mut MyApp,
        ui: &Ui,
        folder: FavoriteFolderId,
        before: Option<FavoriteItemId>,
        clipboard: bool,
    ) {
        if !app.favorites.can_edit() {
            return;
        }
        if app.demo_workspace_epoch != self.epoch
            || self.revision != app.favorites.library.revision()
        {
            app.favorites.error = Some("Favorites changed. Select the items again.".into());
            return;
        }
        app.favorites.clear_cut = self.cut && clipboard;
        app.change_favorites(ui.ctx(), move |library| {
            ensure!(
                library.revision() == self.revision,
                "Favorites changed during the move"
            );
            if self.cut {
                library.move_items(&self.items, folder, before)
            } else {
                library.copy_items(&self.items, folder, before)
            }
        });
    }

    pub fn drop_into(
        app: &mut MyApp,
        ui: &Ui,
        response: &Response,
        folder: FavoriteFolderId,
        before: Option<FavoriteItemId>,
    ) {
        if !app.favorites.can_edit() || !response.contains_pointer() {
            return;
        }
        let Some(drag) = response.dnd_hover_payload::<Self>() else {
            return;
        };
        if drag.epoch != app.demo_workspace_epoch
            || drag.items.contains(&folder.into())
            || before.is_some_and(|id| drag.items.contains(&id))
        {
            return;
        }
        let stroke = Stroke::new(2., ui.visuals().selection.stroke.color);
        if before.is_some() {
            ui.painter()
                .hline(response.rect.x_range(), response.rect.top(), stroke);
        } else {
            ui.painter()
                .rect_stroke(response.rect, 2., stroke, eframe::egui::StrokeKind::Inside);
        }
        if let Some(payload) = response.dnd_release_payload::<Self>() {
            (*payload).clone().apply(app, ui, folder, before, false);
        }
    }
}
