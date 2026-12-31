use crate::app::MyApp;
use crate::icons::portal_target_icon_in;
use crate::navigation_disposition::NavigationDisposition;
use crate::portal_drag_destination::PortalDragDestination;
use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_shell::FavoriteId;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Id;
use eframe::egui::ImageSource;
use eframe::egui::PointerButton;
use eframe::egui::Rect;
use eframe::egui::Response;
use eframe::egui::Sense;
use eframe::egui::Ui;

type OnDrop = Box<dyn Fn(&mut MyApp, PortalTabId) + Send + Sync>;

/// A destination held between a primary drag and a workspace drop. Keep the
/// complete link so a drop inherits the same account and search as a click.
pub(crate) struct PortalNavigationDrag {
    destination: PortalDragDestination,
    pub title: String,
    pub icon: ImageSource<'static>,
    pub source_tab: Option<PortalTabId>,
    /// A reorder gesture is valid only inside the list that supplied the link.
    pub reorder_list: Option<Id>,
    /// Ignore releases back over the source widget or its resource rail.
    pub origin: Rect,
    /// Additional view state such as a selected log message. Set it only
    /// after a successful drop, never on hover, drag start, or cancellation.
    after_open: Option<OnDrop>,
}

impl PortalNavigationDrag {
    /// Set only while drawing a pane. Global controls use the active tab.
    pub(crate) fn rendering_tab_id() -> Id {
        Id::new("portal_rendering_tab")
    }

    fn link(response: &Response, open: PortalTabOpen) -> Self {
        let target = open.target();
        Self {
            title: target.title().into_owned(),
            icon: portal_target_icon_in(None, target),
            source_tab: response
                .ctx
                .data(|data| data.get_temp(Self::rendering_tab_id())),
            reorder_list: None,
            origin: response.interact_rect,
            after_open: None,
            destination: PortalDragDestination::Tab(open),
        }
    }

    /// Add drag sensing to an ordinary link, button or custom-painted control.
    /// Keep its widget ID and click behavior. Only resolve the target once a
    /// drag actually starts, and leave Alt-drag and other payloads alone.
    pub fn register(
        response: &Response,
        link: impl FnOnce() -> Option<PortalTabOpen>,
        configure: impl FnOnce(&mut Self),
    ) {
        Self::begin(response, || {
            let mut drag = Self::link(response, link()?);
            configure(&mut drag);
            Some(drag)
        });
    }

    pub fn favorite(app: &MyApp, response: &Response, id: FavoriteId) {
        Self::begin(response, || {
            let favorite = app.favorites.library.favorite(id)?;
            Some(Self {
                title: favorite.name.clone(),
                icon: app.favorite_icon(&favorite.address),
                source_tab: Some(app.tabs.active_id()),
                reorder_list: None,
                origin: response.interact_rect,
                after_open: None,
                destination: PortalDragDestination::Favorite {
                    id,
                    epoch: app.demo_workspace_epoch,
                    address: favorite.address.clone(),
                },
            })
        });
    }

    pub fn open(&self) -> Option<&PortalTabOpen> {
        match &self.destination {
            PortalDragDestination::Tab(open) => Some(open),
            PortalDragDestination::Favorite { .. } => None,
        }
    }

    pub fn drop_favorite(&self, app: &mut MyApp, disposition: NavigationDisposition) -> bool {
        let PortalDragDestination::Favorite { id, epoch, address } = &self.destination else {
            return false;
        };
        if *epoch == app.demo_workspace_epoch
            && app
                .favorites
                .library
                .favorite(*id)
                .is_some_and(|item| &item.address == address)
            && let Some(tab) = self.source_tab
            && app.select_tab_for_navigation(tab)
        {
            app.submit_favorite(*id, disposition);
        } else {
            app.favorites.error = Some("Favorite or source changed. Drag the item again.".into());
        }
        true
    }

    fn begin(response: &Response, build: impl FnOnce() -> Option<Self>) {
        let response = response.interact(Sense::drag());
        if response.dragged_by(PointerButton::Primary) {
            if response.drag_started()
                && !DragAndDrop::has_any_payload(&response.ctx)
                && let Some(drag) = build()
            {
                response.dnd_set_drag_payload(drag);
            }
            if DragAndDrop::has_payload_of_type::<Self>(&response.ctx) {
                response.ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        }
    }

    /// Provide a draggable page button whose caller owns its click policy.
    pub fn page_button(ui: &mut Ui, label: &str, page: PortalPage) -> Response {
        let response = ui.button(label);
        Self::page(&response, page, |_| {});
        response
    }

    pub fn page(response: &Response, page: PortalPage, configure: impl FnOnce(&mut Self)) {
        Self::register(
            response,
            || Some(PortalTabOpen::Current(PortalTabTarget::Page(page))),
            configure,
        );
    }

    pub fn after_open(
        &mut self,
        configure: impl Fn(&mut MyApp, PortalTabId) + Send + Sync + 'static,
    ) {
        self.after_open = Some(Box::new(configure));
    }

    pub fn seed_tab(&self, app: &mut MyApp, tab: PortalTabId) {
        if let Some(open) = self.open() {
            open.seed_tab(app, tab);
        }
        if let Some(configure) = &self.after_open {
            configure(app, tab);
        }
    }
}
