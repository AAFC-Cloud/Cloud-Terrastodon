use crate::portal_route::PortalRoute;
use crate::portal_tab_id::PortalTabId;
use crate::shell_icon::ShellIcon;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Id;
use eframe::egui::PointerButton;
use eframe::egui::Rect;
use eframe::egui::Response;
use eframe::egui::Sense;

/// A generic navigation destination held between a primary drag and a workspace drop.
#[derive(Clone)]
pub struct ShellNavigationDrag<R> {
    pub target: R,
    pub title: String,
    pub icon: ShellIcon,
    pub source_tab: Option<PortalTabId>,
    /// A reorder gesture is valid only inside the list that supplied the link.
    pub reorder_list: Option<Id>,
    /// Ignore releases back over the source widget or its resource rail.
    pub origin: Rect,
}

impl<R> ShellNavigationDrag<R>
where
    R: PortalRoute + Send + Sync,
{
    /// Set only while drawing a pane. Global controls use the active tab.
    #[must_use]
    pub fn rendering_tab_id() -> Id {
        Id::new("portal_rendering_tab")
    }

    /// Add drag sensing to an ordinary link, button, or custom-painted control.
    /// Keeps its widget ID and click behavior, resolving the target only once a
    /// drag actually starts.
    pub fn register(
        response: &Response,
        target: impl FnOnce() -> Option<R>,
        configure: impl FnOnce(&mut Self),
    ) {
        let response = response.interact(Sense::drag());
        if response.dragged_by(PointerButton::Primary) {
            if response.drag_started()
                && !DragAndDrop::has_any_payload(&response.ctx)
                && let Some(target) = target()
            {
                let mut drag = Self {
                    target,
                    title: String::new(),
                    icon: ShellIcon::Glyph("•"),
                    source_tab: response
                        .ctx
                        .data(|data| data.get_temp(Self::rendering_tab_id())),
                    reorder_list: None,
                    origin: response.interact_rect,
                };
                configure(&mut drag);
                response.dnd_set_drag_payload(drag);
            }
            if DragAndDrop::has_payload_of_type::<Self>(&response.ctx) {
                response.ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
        }
    }
}
