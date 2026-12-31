use crate::cross_window_drop_target::CrossWindowDropTarget;
use crate::cross_window_tab_drag::CrossWindowTabDrag;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_route::PortalRoute;
use crate::portal_shell::PortalShell;
use crate::portal_tab_action::PortalTabAction;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_metadata::PortalTabMetadata;
use crate::portal_tabs::PortalTabs;
use crate::portal_window_id::PortalWindowId;
use crate::shell_appearance_preferences::ShellAppearancePreferences;
use crate::shell_custom_navigation_drag::ShellCustomNavigationDrag;
use crate::shell_icon::ShellIcon;
use crate::shell_nav_item::ShellNavItem;
use crate::shell_omnibar_resolution::ShellOmnibarResolution;
use crate::shell_resource_header::ShellResourceHeader;
use crate::shell_tab_open::ShellTabOpen;
use crate::shell_theme_resource::ShellThemeResource;
use crate::shell_theme_store::ShellThemeStore;
use crate::sidebar_state::SidebarState;
use eframe::egui::Context;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Margin;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::Visuals;
use std::borrow::Cow;

/// Host contract implemented by desktop applications embedding [`PortalShell`].
///
/// Minimal hosts only need to implement state accessors, route metadata,
/// main navigation items, and [`Self::show_view`]. Richer hosts (such as Cloud
/// Terrastodon) can selectively override chrome regions like the Omnibar,
/// status bar, or pane content while keeping shared multi-window, split, tab,
/// and tear-off mechanics.
pub trait PortalShellHost<R, M = ()>
where
    R: PortalRoute + Send + Sync,
    M: PortalTabMetadata<R>,
{
    fn tabs(&self) -> &PortalTabs<R, M>;
    fn tabs_mut(&mut self) -> &mut PortalTabs<R, M>;

    fn cross_window_drag(&self) -> Option<&CrossWindowTabDrag>;
    fn cross_window_drag_mut(&mut self) -> &mut Option<CrossWindowTabDrag>;

    /// Application display name appended to secondary window titles.
    fn app_title(&self) -> &str;

    /// Display title for `route` in tab rails, window titles, and drag previews.
    fn route_title<'a>(&'a self, tab: Option<PortalTabId>, route: &'a R) -> Cow<'a, str>;

    /// Icon rendered for `route` in tab rails, breadcrumbs, and drag previews.
    fn route_icon(&self, tab: Option<PortalTabId>, route: &R) -> ShellIcon;

    /// Render the host view body for `route` inside `tab`.
    fn show_view(
        &mut self,
        ui: &mut Ui,
        window: PortalWindowId,
        pane: PortalPaneId,
        tab: PortalTabId,
        route: &R,
    );

    /// Short label for `route` inside hierarchy breadcrumbs (defaults to [`Self::route_title`]).
    fn route_breadcrumb_title<'a>(
        &'a self,
        tab: Option<PortalTabId>,
        route: &'a R,
    ) -> Cow<'a, str> {
        self.route_title(tab, route)
    }

    /// Structural parent trail from Home down to `route` (inclusive).
    /// Returning fewer than 2 entries hides the Hierarchy breadcrumbs row.
    fn route_hierarchy(&self, _route: &R) -> Vec<R> {
        Vec::new()
    }

    /// Optional dedicated History route opened by the toolbar History control.
    fn history_route(&self) -> Option<R> {
        None
    }

    /// Optional Themes management route linked from shell toolbar and status bar context menus.
    fn themes_route(&self) -> Option<R> {
        None
    }

    /// Optional resource identity banner rendered below breadcrumbs and above Resource nav + View.
    fn resource_header(&self, _tab: PortalTabId, _route: &R) -> Option<ShellResourceHeader<R>> {
        None
    }

    /// Optional right-aligned actions rendered inside the resource header banner.
    fn show_resource_header_actions(
        &mut self,
        _ui: &mut Ui,
        _window: PortalWindowId,
        _pane: PortalPaneId,
        _tab: PortalTabId,
        _route: &R,
    ) {
    }

    /// CLI-equivalent address shown in the default Omnibar for `route`.
    fn route_address(&self, route: &R) -> String {
        self.route_title(None, route).into_owned()
    }

    /// Placeholder text shown when the default Omnibar address field is empty.
    fn omnibar_hint(&self) -> &str {
        "Search or open a route..."
    }

    /// Resolve a submitted Omnibar command or route search query.
    fn resolve_omnibar(&mut self, _query: &str) -> ShellOmnibarResolution<R> {
        ShellOmnibarResolution::NoOp
    }

    /// Whether the Refresh action is enabled for `route` in `tab`.
    fn can_refresh(&self, _tab: PortalTabId, _route: &R) -> bool {
        false
    }

    /// Refresh the data backing `route` in `tab`.
    fn refresh(&mut self, _ui: &mut Ui, _tab: PortalTabId, _route: &R) {}

    /// Entries rendered in the default Main Navigation rail.
    fn main_nav_items(
        &self,
        _ui: &Ui,
        _window: PortalWindowId,
        _pane: PortalPaneId,
    ) -> Vec<ShellNavItem<R>> {
        Vec::new()
    }

    /// Whether `route` renders a context-specific Resource Navigation rail.
    fn has_resource_nav(&self, _route: &R) -> bool {
        false
    }

    /// Render the context-specific Resource Navigation rail for `route`, if any.
    fn show_resource_nav(
        &mut self,
        _ui: &mut Ui,
        _window: PortalWindowId,
        _pane: PortalPaneId,
        _route: &R,
    ) -> Option<ShellTabOpen<R>> {
        None
    }

    /// Inner margin applied around [`Self::show_view`] by the default pane content renderer.
    fn view_margin(&self, _route: &R) -> Margin {
        Margin::symmetric(16, 12)
    }

    /// Render host-owned status items inside the default docked Status Bar.
    fn show_status_bar_items(
        &mut self,
        _ui: &mut Ui,
        _window: PortalWindowId,
        _pane: Option<PortalPaneId>,
    ) {
    }

    /// Render floating status / toast overlays when Status Bar presentation is `Floating`.
    fn show_floating_status(&mut self, _ui: &mut Ui) {}

    /// Main navigation sidebar state for the root window when `main_per_pane` is false.
    fn root_main_navigation(&self) -> SidebarState {
        self.tabs().window_navigation(PortalWindowId::ROOT)
    }

    /// Persist main navigation sidebar state for the root window when `main_per_pane` is false.
    fn set_root_main_navigation(&mut self, state: SidebarState) {
        self.tabs_mut()
            .set_window_navigation(PortalWindowId::ROOT, state);
    }

    /// Resolve the active [`ShellThemeResource`] for `window` across
    /// `Shared Global -> Per-App -> Per-Window`.
    fn theme_for_window(
        &self,
        ctx: &Context,
        window: PortalWindowId,
        system_dark: bool,
    ) -> ShellThemeResource {
        let appearance = ShellAppearancePreferences::load(ctx);
        ShellThemeStore::cached(ctx).resolve_theme(&appearance, window, system_dark)
    }

    /// Resolve `Visuals` for `window` using the host's palette and persisted theme preference.
    fn visuals_for_window(
        &self,
        ctx: &Context,
        window: PortalWindowId,
        system_dark: bool,
    ) -> Visuals {
        self.theme_for_window(ctx, window, system_dark).to_visuals()
    }

    /// Return `false` while a modal dialog (such as an unsaved-edits guard) owns keyboard shortcuts.
    fn shortcuts_enabled(&self) -> bool {
        true
    }

    /// Application commands run once in the focused viewport before sidebar keys.
    fn handle_application_shortcuts(&mut self, _ui: &Ui) {}

    /// Hosts that reserve the vertical-tabs chord can supply an alternative.
    fn vertical_tabs_shortcut(&self) -> KeyboardShortcut {
        PortalShell::TOGGLE_TABS_VERTICAL_SHORTCUT
    }

    /// Render host dialogs even when the omnibar is hidden.
    fn show_window_overlays(&mut self, _ui: &mut Ui, _window: PortalWindowId) {}

    /// Invoked once at the beginning of [`PortalShell::draw`] before loading preferences or drawing windows.
    fn on_frame_begin(&mut self, _ui: &mut Ui) {}

    /// Invoked after the root window draws and before secondary viewports draw (e.g., OS file drop handling).
    fn on_root_window_after(&mut self, _ctx: &Context) {}

    /// Invoked at the end of [`PortalShell::draw`] after cross-window drags and viewport lifecycle finish.
    fn on_frame_end(&mut self, _ctx: &Context) {}

    /// Invoked whenever [`PortalShell`] switches the active window or active tab context for rendering.
    fn on_active_context_changed(&mut self) {}

    /// Invoked right before drawing a pane's active tab content.
    fn on_before_render_tab(&mut self, _pane: PortalPaneId, _tab: PortalTabId) {}

    /// Invoked right after drawing a pane's active tab content and restoring the prior active tab.
    fn on_after_render_tab(&mut self, _pane: PortalPaneId, _tab: PortalTabId) {}

    /// Invoked when tabs are created, navigated, closed, or moved across windows.
    fn on_tabs_changed(&mut self) {}

    /// Close a secondary OS viewport requested by the window manager.
    fn close_secondary_window(&mut self, window: PortalWindowId) {
        let _ = self.tabs_mut().close_window(window);
        self.on_tabs_changed();
    }

    /// Apply a tab rail, shortcut, or drag-and-drop action.
    fn apply_tab_action(&mut self, ui: &mut Ui, action: PortalTabAction)
    where
        Self: Sized,
    {
        PortalShell::apply_default_tab_action(self, ui, action);
    }

    /// Apply a generic navigation open action, returning whether the current view should stop drawing.
    fn apply_tab_open(&mut self, ui: &mut Ui, open: ShellTabOpen<R>) -> bool
    where
        Self: Sized,
    {
        PortalShell::apply_default_tab_open(self, ui, open)
    }

    /// Handle window-level history keyboard/mouse shortcuts (`Alt+Left/Right`, side buttons).
    fn handle_history_input(&mut self, ui: &Ui)
    where
        Self: Sized,
    {
        PortalShell::handle_default_history_input(self, ui);
    }

    /// Middle-click normally opens links in the background. Views using it
    /// to pan can opt in over their drawing surface before input is routed.
    fn middle_press_activates_pane(&self, _ui: &Ui, _pane: PortalPaneId, _route: &R) -> bool {
        false
    }

    /// Handle split-pane side mouse buttons (`Extra1`/`Extra2`) over `tab`.
    fn handle_pane_history_buttons(&mut self, ui: &Ui, tab: PortalTabId)
    where
        Self: Sized,
    {
        PortalShell::handle_default_pane_history_buttons(self, ui, tab);
    }

    /// Render the Omnibar panel for `window` and return its bounding rectangle.
    fn show_omnibar(&mut self, ui: &mut Ui, window: PortalWindowId, focused: bool) -> Rect
    where
        Self: Sized,
    {
        PortalShell::show_default_omnibar(self, ui, window, focused)
    }

    /// Render the Main Navigation rail for `window` / `pane`.
    fn show_main_nav(&mut self, ui: &mut Ui, window: PortalWindowId, pane: PortalPaneId)
    where
        Self: Sized,
    {
        PortalShell::show_default_main_nav(self, ui, window, pane);
    }

    /// Render the docked Status Bar panel for `window` (and optional `pane` when per-pane).
    fn show_status_bar(&mut self, ui: &mut Ui, window: PortalWindowId, pane: Option<PortalPaneId>)
    where
        Self: Sized,
    {
        PortalShell::show_default_status_bar(self, ui, window, pane);
    }

    /// Render the pane interior (Resource nav, breadcrumbs, and View) for `tab` displaying `route`.
    fn show_pane_content(
        &mut self,
        ui: &mut Ui,
        window: PortalWindowId,
        pane: PortalPaneId,
        tab: PortalTabId,
        route: &R,
    ) where
        Self: Sized,
    {
        PortalShell::show_default_pane_content(self, ui, window, pane, tab, route);
    }

    /// Optional context menu rendered on empty CentralPanel background right-clicks.
    /// Host actions on the clicked tab, which may be in an inactive pane.
    fn show_tab_context_actions(&self, _ui: &mut Ui, _tab: PortalTabId, _route: &R) {}

    fn show_background_context_menu(&mut self, _ui: &mut Ui, _window: PortalWindowId) {}

    /// Optional custom drag-preview tooltip when the host uses a domain-specific drag payload.
    fn show_extra_drag_preview(&self, _ui: &mut Ui, _pointer: Pos2) {}

    /// Optional hook to handle domain-specific workspace drop payloads (returns `true` if handled).
    fn handle_custom_workspace_drop(
        &mut self,
        _ui: &Ui,
        _destination: PortalPaneId,
        _bounds: Rect,
        _content: Rect,
        _pointer: Pos2,
    ) -> bool {
        false
    }

    /// Inspect an active host-specific navigation drag payload so [`PortalShell`] can
    /// track cross-window drop targets, render the floating OS drag preview, and tear
    /// the dragged item off into a new OS window on release.
    fn active_custom_navigation_drag(
        &mut self,
        _ctx: &Context,
    ) -> Option<ShellCustomNavigationDrag> {
        None
    }

    /// Complete a host-specific navigation drag dropped onto another OS window
    /// (`target = Some(...)`) or torn off outside all OS windows (`target = None`, with
    /// the new window's `position` and `size`).
    ///
    /// Return `true` when the host opened the dragged destination.
    fn complete_custom_navigation_drag(
        &mut self,
        _ctx: &Context,
        _target: Option<CrossWindowDropTarget>,
        _position: Option<Pos2>,
        _size: Vec2,
    ) -> bool {
        false
    }

    /// Discard any retained host-specific navigation drag payload when a drag ends
    /// without a cross-window drop or tear-off.
    fn clear_custom_navigation_drag(&mut self, _ctx: &Context) {}
}
