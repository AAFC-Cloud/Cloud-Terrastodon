use crate::cross_window_tab_drag::CrossWindowTabDrag;
use crate::portal_browser_control::PortalBrowserControl;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_pane_layout::PortalPaneLayout;
use crate::portal_route::PortalRoute;
use crate::portal_shell_host::PortalShellHost;
use crate::portal_split_handle::show_split_junctions;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab::PortalTab;
use crate::portal_tab_action::PortalTabAction;
use crate::portal_tab_drag::PortalTabDrag;
use crate::portal_tab_group_ui::show_tab_group_header;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_menu::CLOSE_TAB_SHORTCUT;
use crate::portal_tab_menu::DUPLICATE_TAB_SHORTCUT;
use crate::portal_tab_menu::NEW_TAB_SHORTCUT;
use crate::portal_tab_menu::REFRESH_TAB_SHORTCUT;
use crate::portal_tab_menu::REOPEN_TAB_SHORTCUT;
use crate::portal_tab_menu::show_portal_tab_menu;
use crate::portal_tab_menu::show_reopen_tab_item;
use crate::portal_tab_metadata::PortalTabMetadata;
use crate::portal_typography;
use crate::portal_window::PortalWindow;
use crate::portal_window_id::PortalWindowId;
use crate::portal_window_pane_geometry::PortalWindowPaneGeometry;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_appearance_preferences::ShellAppearancePreferences;
use crate::shell_breadcrumbs::show_hierarchy_breadcrumbs;
use crate::shell_breadcrumbs::show_visit_breadcrumbs;
use crate::shell_custom_navigation_drag::ShellCustomNavigationDrag;
use crate::shell_icon::ShellIcon;
use crate::shell_nav_item::ShellNavItem;
use crate::shell_navigation_drag::ShellNavigationDrag;
use crate::shell_omnibar_resolution::ShellOmnibarResolution;
use crate::shell_omnibar_state::ShellOmnibarState;
use crate::shell_tab_open::ShellTabOpen;
use crate::shell_theme_resource::ShellThemeResource;
use crate::shell_workspace::navigation_drop;
use crate::shell_workspace::paint_workspace_drop_preview;
use crate::shell_workspace::track_alt_tab_drag;
use crate::sidebar_collapse_all_strip::SidebarCollapseAllStrip;
use crate::sidebar_expansion_toggle::show_vertical_expand_controls;
use crate::sidebar_expansion_toggle::sidebar_vertical_collapse_all_button;
use crate::sidebar_state::SidebarState;
use crate::status_bar_presentation::StatusBarPresentation;
use crate::ui_element_visibility::UiElementVisibility;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Align;
use eframe::egui::Align2;
use eframe::egui::Area;
use eframe::egui::Atom;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Color32;
use eframe::egui::Context;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Event;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::InputState;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::Order;
use eframe::egui::Painter;
use eframe::egui::Panel;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::TextWrapMode;
use eframe::egui::Theme;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::Vec2;
use eframe::egui::ViewportBuilder;
use eframe::egui::ViewportCommand;
use eframe::egui::ViewportId;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetText;
use eframe::egui::WidgetType;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;

/// Reusable browser-style multi-window, split-pane desktop shell driver.
pub struct PortalShell;

impl PortalShell {
    /// Toggle the active split's omnibar and breadcrumbs.
    pub const TOGGLE_NAVIGATION_BARS_SHORTCUT: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::NONE, Key::F10);
    /// Toggle horizontal collapse (labels vs icons-only) for the active pane's Tabs rail.
    pub const TOGGLE_TABS_HORIZONTAL_SHORTCUT: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::CTRL, Key::B);
    /// Toggle vertical collapse (shown vs hidden) for the active pane's Tabs rail.
    pub const TOGGLE_TABS_VERTICAL_SHORTCUT: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::B);
    /// Toggle horizontal collapse (labels vs icons-only) for the active pane's Resource nav rail.
    pub const TOGGLE_RESOURCE_NAV_HORIZONTAL_SHORTCUT: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::CTRL, Key::H);
    /// Toggle vertical collapse (shown vs hidden) for the active pane's Resource nav rail.
    pub const TOGGLE_RESOURCE_NAV_VERTICAL_SHORTCUT: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::H);

    /// Draw the root window, any torn-off secondary OS viewports, and live cross-window drag state.
    pub fn draw<H, R, M>(host: &mut H, ui: &mut Ui)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        host.on_frame_begin(ui);
        // Keep placement consistent across all panes and windows for this frame, even
        // when a menu changes the preference midway through rendering.
        host.tabs_mut().navigation = PortalNavigationPreferences::load(ui.ctx());
        let system_dark = matches!(ui.ctx().system_theme(), Some(Theme::Dark));
        let root_theme = host.theme_for_window(ui.ctx(), PortalWindowId::ROOT, system_dark);
        ShellThemeResource::install_active(ui.ctx(), root_theme.clone());
        let focused_window = host.tabs().active_window();
        let font_theme = if focused_window == PortalWindowId::ROOT {
            root_theme
        } else {
            host.theme_for_window(ui.ctx(), focused_window, system_dark)
        };
        portal_typography::sync_theme_fonts(ui, &font_theme.typography);
        let root_visuals = host.visuals_for_window(ui.ctx(), PortalWindowId::ROOT, system_dark);
        ui.ctx().set_visuals(root_visuals);

        Self::draw_window(host, ui, PortalWindowId::ROOT);
        host.on_root_window_after(ui.ctx());

        let secondary_ids = host.tabs().secondary_window_ids();
        let mut closing_windows = Vec::new();
        for window_id in secondary_ids {
            let Some((title, initial_position, initial_size)) =
                host.tabs().window(window_id).map(|window| {
                    let active_title = host.tabs().tab(window.active).map_or_else(
                        || window_id.label(),
                        |tab| host.route_title(Some(tab.id), tab.target()).into_owned(),
                    );
                    (
                        format!("{active_title} — {}", host.app_title()),
                        window.initial_position,
                        window.initial_size,
                    )
                })
            else {
                continue;
            };
            let mut builder = ViewportBuilder::default()
                .with_title(title)
                .with_inner_size(initial_size)
                .with_min_inner_size([320.0, 240.0]);
            #[cfg(windows)]
            {
                builder = builder.with_icon(eframe::egui::IconData::default());
            }
            if let Some(pos) = initial_position {
                builder = builder.with_position(pos);
            }
            ui.ctx()
                .show_viewport_immediate(window_id.viewport_id(), builder, |ui, _class| {
                    Self::draw_window(host, ui, window_id);
                    if ui.input(|input| input.viewport().close_requested()) {
                        closing_windows.push(window_id);
                    }
                });
        }
        for window_id in closing_windows {
            host.close_secondary_window(window_id);
        }

        if host.tabs().window(focused_window).is_some() {
            host.tabs_mut().set_active_window_for_render(focused_window);
            host.on_active_context_changed();
        }

        Self::update_cross_window_tab_drag(host, ui.ctx());
        host.on_frame_end(ui.ctx());
    }

    pub fn draw_window<H, R, M>(host: &mut H, ui: &mut Ui, window_id: PortalWindowId)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if let Some(window) = host.tabs_mut().window_mut(window_id) {
            window.update_viewport_metrics(ui.ctx());
        }
        host.tabs_mut().set_active_window_for_render(window_id);
        host.on_active_context_changed();
        let focused = ui.input(|input| input.focused);
        if focused && host.shortcuts_enabled() {
            host.handle_application_shortcuts(ui);
            host.handle_history_input(ui);
            Self::handle_tab_shortcuts(host, ui);
            Self::handle_sidebar_shortcuts(host, ui);
        }
        let prefs = host.tabs().navigation;
        let system_dark = matches!(ui.ctx().system_theme(), Some(Theme::Dark));
        let window_theme = host.theme_for_window(ui.ctx(), window_id, system_dark);
        ShellThemeResource::install_active(ui.ctx(), window_theme.clone());
        let window_visuals = host.visuals_for_window(ui.ctx(), window_id, system_dark);
        let central_fill = window_theme.palette.canvas_color();
        ui.push_id(("portal-window", window_id), |ui| {
            window_theme.typography.apply_to_ui_style(ui);
            ui.style_mut().visuals = window_visuals;
            if !prefs.toolbar_per_pane
                && !host
                    .tabs()
                    .navigation_bars_hidden(host.tabs().active_pane())
            {
                let _ = host.show_omnibar(ui, window_id, focused);
            }
            if !prefs.main_per_pane {
                let active_pane = host.tabs().active_pane();
                host.show_main_nav(ui, window_id, active_pane);
            }
            if prefs.status_bar == StatusBarPresentation::Docked && !prefs.status_bar_per_pane {
                host.show_status_bar(ui, window_id, None);
            }
            let central = CentralPanel::default()
                .frame(Frame::new().fill(central_fill))
                .show(ui, |ui| Self::show_workspace(host, ui, window_id));
            central
                .response
                .context_menu(|ui| host.show_background_context_menu(ui, window_id));
            Self::show_tab_drag_preview(host, ui);
            if prefs.status_bar == StatusBarPresentation::Floating && window_id.is_root() {
                host.show_floating_status(ui);
            }
            host.show_window_overlays(ui, window_id);
        });
    }

    pub fn show_workspace<H, R, M>(host: &mut H, ui: &mut Ui, window_id: PortalWindowId)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let bounds = ui.available_rect_before_wrap();
        ui.set_min_size(bounds.size());
        if let Some(window) = host.tabs_mut().window_mut(window_id) {
            window.pane_geometries.clear();
        }
        let layout = host.tabs().window_layout(window_id).clone();
        Self::show_workspace_node(host, ui, window_id, &layout, bounds);
        let mut handles = Vec::new();
        host.tabs()
            .window_layout(window_id)
            .split_handles(bounds, &mut handles);
        show_split_junctions(ui, &handles, |marker, bounds, center| {
            host.tabs_mut().resize_split(marker, bounds, center);
        });
        if let Some(drag) = host.cross_window_drag()
            && let Some(target) = drag.hovered_target
            && target.window == window_id
            && let Some(pane_bounds) = drag.hovered_pane_bounds
        {
            paint_workspace_drop_preview(ui, pane_bounds, target.side, target.join);
        }
    }

    fn show_workspace_node<H, R, M>(
        host: &mut H,
        ui: &mut Ui,
        window_id: PortalWindowId,
        layout: &PortalPaneLayout,
        bounds: Rect,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if !bounds.is_positive() {
            return;
        }
        match layout {
            PortalPaneLayout::Pane(id) => {
                Self::show_workspace_pane(host, ui, window_id, *id, bounds);
            }
            PortalPaneLayout::Split {
                marker,
                divider,
                children,
            } => {
                let mut division = *divider;
                let (_, handle, _) = division.layout(bounds);
                let response = ui
                    .interact(
                        handle,
                        ui.id().with(("split-divider", marker)),
                        Sense::drag(),
                    )
                    .on_hover_and_drag_cursor(if division.horizontal() {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::ResizeVertical
                    });
                if response.dragged()
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    host.tabs_mut().resize_split(*marker, bounds, pointer);
                    division.resize(bounds, pointer);
                }
                let (first, handle, second) = division.layout(bounds);
                ui.painter().rect_filled(
                    handle,
                    0.0,
                    UiThemeColors::split_divider_fill(
                        ui.visuals(),
                        response.hovered() || response.dragged(),
                    ),
                );
                Self::show_workspace_node(host, ui, window_id, &children[0], first);
                Self::show_workspace_node(host, ui, window_id, &children[1], second);
            }
        }
    }

    fn show_workspace_pane<H, R, M>(
        host: &mut H,
        ui: &mut Ui,
        window_id: PortalWindowId,
        id: PortalPaneId,
        bounds: Rect,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let Some(initial_tab) = host.tabs().pane_active(id) else {
            return;
        };
        let initial_target = host.tabs().tab(initial_tab).map(|tab| tab.target().clone());
        let initial_has_resource_nav = initial_target
            .as_ref()
            .is_some_and(|route| host.has_resource_nav(route));
        let initial_visible_rails =
            usize::from(!host.tabs().pane_tabs_rail(id).collapsed_vertically)
                + usize::from(!Self::main_nav_state(host, id).collapsed_vertically)
                + usize::from(
                    initial_has_resource_nav
                        && !host
                            .tabs()
                            .pane_resource_navigation(id)
                            .collapsed_vertically,
                );
        let mut pane = ui.new_child(
            UiBuilder::new()
                .id_salt(("portal-pane", id))
                .max_rect(bounds)
                .layout(Layout::top_down(Align::Min)),
        );
        pane.shrink_clip_rect(bounds);
        host.handle_pane_history_buttons(&pane, initial_tab);
        if host.tabs().navigation.toolbar_per_pane && !host.tabs().navigation_bars_hidden(id) {
            Self::pane_omnibar(host, &mut pane, window_id, initial_tab);
        }
        SidebarCollapseAllStrip::begin(pane.ctx(), initial_visible_rails >= 2);
        Self::show_tabs_bar(host, &mut pane, id);
        let Some(tab) = host.tabs().pane_active(id) else {
            let _ = SidebarCollapseAllStrip::finish(pane.ctx());
            return;
        };
        let Some(target) = host.tabs().tab(tab).map(|tab| tab.target().clone()) else {
            let _ = SidebarCollapseAllStrip::finish(pane.ctx());
            return;
        };
        let (pressed, middle) = pane.input(|input| {
            (
                input.pointer.any_pressed(),
                input.pointer.button_pressed(PointerButton::Middle),
            )
        });
        if pressed
            && host.tabs().active_id() != tab
            && pane.rect_contains_pointer(pane.available_rect_before_wrap())
            && (!middle || host.middle_press_activates_pane(&pane, id, &target))
            && let Some(index) = host.tabs().index_of(tab)
        {
            host.tabs_mut().select(index);
            pane.ctx().request_repaint();
        }

        let previous = host.tabs().active_id();
        host.tabs_mut().set_active_for_render(tab);
        host.on_before_render_tab(id, tab);
        pane.ctx().data_mut(|data| {
            data.insert_temp(ShellNavigationDrag::<R>::rendering_tab_id(), tab);
        });
        if host.tabs().navigation.main_per_pane {
            host.show_main_nav(&mut pane, window_id, id);
        }
        if host.tabs().navigation.status_bar == StatusBarPresentation::Docked
            && host.tabs().navigation.status_bar_per_pane
        {
            host.show_status_bar(&mut pane, window_id, Some(id));
            // Per-pane status bar lifts the resource rail's bottom above the
            // tabs/main rails; avoid reserving an unaligned strip inside it.
            SidebarCollapseAllStrip::set_active(pane.ctx(), false);
        }
        let content_bounds = pane.available_rect_before_wrap();
        if let Some(window) = host.tabs_mut().window_mut(window_id) {
            window.pane_geometries.push(PortalWindowPaneGeometry {
                pane: id,
                bounds,
                content: content_bounds,
            });
        }
        // A navigation item can change the active tab while laying out the rail.
        if content_bounds.is_positive()
            && host.tabs().active_id() == tab
            && host.tabs().active() == &target
        {
            track_alt_tab_drag(&pane, tab, content_bounds);
            let mut content = pane.new_child(
                UiBuilder::new()
                    .id_salt(("portal-tab-content", tab))
                    .max_rect(content_bounds)
                    .layout(Layout::top_down(Align::Min)),
            );
            content.shrink_clip_rect(content_bounds);
            host.show_pane_content(&mut content, window_id, id, tab, &target);
        }
        if let Some(strip_rect) = SidebarCollapseAllStrip::finish(pane.ctx())
            && sidebar_vertical_collapse_all_button(&mut pane, strip_rect)
        {
            let mut tabs_rail = host.tabs().pane_tabs_rail(id);
            tabs_rail.collapsed_vertically = true;
            host.tabs_mut().set_pane_tabs_rail(id, tabs_rail);
            let mut main = Self::main_nav_state(host, id);
            main.collapsed_vertically = true;
            Self::set_main_nav_state(host, id, main);
            if host.has_resource_nav(&target) {
                let mut resource = host.tabs().pane_resource_navigation(id);
                resource.collapsed_vertically = true;
                host.tabs_mut().set_pane_resource_navigation(id, resource);
            }
            pane.ctx().request_repaint();
        }
        pane.ctx().data_mut(|data| {
            data.remove::<PortalTabId>(ShellNavigationDrag::<R>::rendering_tab_id());
        });
        // Rendering an inactive split must not switch the toolbar's content state.
        if host.tabs().active_id() == tab && host.tabs().active() == &target {
            host.tabs_mut().set_active_for_render(previous);
        }
        host.on_after_render_tab(id, tab);
        Self::show_workspace_drop_target(host, &pane, id, bounds, content_bounds);
    }

    fn pane_omnibar<H, R, M>(host: &mut H, ui: &mut Ui, window_id: PortalWindowId, tab: PortalTabId)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let previous = host.tabs().active_id();
        host.tabs_mut().set_active_for_render(tab);
        host.on_active_context_changed();
        ui.data_mut(|data| data.insert_temp(ShellNavigationDrag::<R>::rendering_tab_id(), tab));
        let bar = host.show_omnibar(ui, window_id, previous == tab);
        ui.data_mut(|data| {
            data.remove::<PortalTabId>(ShellNavigationDrag::<R>::rendering_tab_id())
        });
        if previous != tab && host.tabs().active_id() == tab {
            if ui.rect_contains_pointer(bar)
                && ui.input(|input| {
                    input.pointer.primary_pressed() || input.pointer.secondary_pressed()
                })
                && let Some(index) = host.tabs().index_of(tab)
            {
                host.tabs_mut().select(index);
                ui.ctx().request_repaint();
            } else {
                host.tabs_mut().set_active_for_render(previous);
            }
            host.on_active_context_changed();
        }
    }

    fn show_workspace_drop_target<H, R, M>(
        host: &mut H,
        ui: &Ui,
        destination: PortalPaneId,
        bounds: Rect,
        content: Rect,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) else {
            return;
        };
        if !content.contains(pointer) || !ui.rect_contains_pointer(content) {
            return;
        }
        // Resource content can accept a tab as data without moving the tab.
        if host.handle_custom_workspace_drop(ui, destination, bounds, content, pointer) {
            host.cross_window_drag_mut().take();
            host.clear_custom_navigation_drag(ui.ctx());
            ui.ctx().data_mut(|data| {
                data.remove::<ShellCustomNavigationDrag>(Id::new(
                    "portal_cross_window_custom_nav_drag",
                ));
            });
            return;
        }
        if let Some(drag) = DragAndDrop::payload::<PortalTabDrag>(ui.ctx()) {
            let tabs = drag.tabs(host.tabs());
            if tabs.is_empty() {
                return;
            }
            let join = host.tabs().is_split()
                && content.shrink2(content.size() * 0.22).contains(pointer)
                && tabs.iter().any(|&id| {
                    host.tabs()
                        .tab(id)
                        .is_some_and(|tab| tab.pane != destination)
                });
            let side = PortalSplitSide::nearest(content, pointer);
            paint_workspace_drop_preview(ui, bounds, side, join);
            if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
                DragAndDrop::take_payload::<PortalTabDrag>(ui.ctx());
                host.cross_window_drag_mut().take();
                if join {
                    host.tabs_mut().move_tabs_to_pane(&tabs, destination);
                } else {
                    host.tabs_mut().split_tabs(&tabs, destination, side);
                }
                host.on_tabs_changed();
                host.on_active_context_changed();
                ui.ctx().request_repaint();
            }
            return;
        }
        if let Some((drag, split)) =
            navigation_drop::<R>(ui, bounds, content, pointer, host.tabs().is_split())
        {
            host.cross_window_drag_mut().take();
            ui.ctx().data_mut(|data| {
                data.remove::<ShellNavigationDrag<R>>(Id::new("portal_cross_window_nav_drag"));
            });
            if let Some(side) = split {
                host.tabs_mut()
                    .open_in_split(drag.target.clone(), destination, side);
            } else {
                host.tabs_mut()
                    .open_in_pane(drag.target.clone(), destination);
            }
            host.on_tabs_changed();
            host.on_active_context_changed();
            ui.ctx().request_repaint();
        }
    }

    pub fn update_cross_window_tab_drag<H, R, M>(host: &mut H, ctx: &Context)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let primary_down = CrossWindowTabDrag::query_os_primary_button_down()
            .unwrap_or_else(|| ctx.input(|input| input.pointer.primary_down()));
        let cursor_px = CrossWindowTabDrag::query_os_cursor_px();
        Self::update_cross_window_tab_drag_with_input(host, ctx, primary_down, cursor_px);
    }

    /// Drive cross-window drag tracking and tear-off/drop completion from explicit pointer
    /// button and physical cursor inputs (used by [`Self::update_cross_window_tab_drag`] and
    /// headless multi-window tests).
    #[expect(
        clippy::too_many_lines,
        reason = "Coordinates tab, built-in navigation, and host-specific navigation cross-window drags in one state machine"
    )]
    pub fn update_cross_window_tab_drag_with_input<H, R, M>(
        host: &mut H,
        ctx: &Context,
        primary_down: bool,
        cursor_px: Option<Pos2>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let nav_drag_storage = Id::new("portal_cross_window_nav_drag");
        let custom_nav_storage = Id::new("portal_cross_window_custom_nav_drag");
        let active_tab_payload = DragAndDrop::payload::<PortalTabDrag>(ctx).map(|drag| *drag);
        let active_nav_payload =
            DragAndDrop::payload::<ShellNavigationDrag<R>>(ctx).map(|drag| (*drag).clone());
        let active_custom_payload = if active_tab_payload.is_none() && active_nav_payload.is_none()
        {
            host.active_custom_navigation_drag(ctx)
        } else {
            None
        };

        if let Some(payload) = active_tab_payload {
            ctx.data_mut(|data| {
                data.remove::<ShellNavigationDrag<R>>(nav_drag_storage);
                data.remove::<ShellCustomNavigationDrag>(custom_nav_storage);
            });
            host.clear_custom_navigation_drag(ctx);
            let source_window = payload
                .tabs(host.tabs())
                .first()
                .and_then(|id| host.tabs().tab_window(*id))
                .unwrap_or(PortalWindowId::ROOT);
            let windows = host.tabs().windows().to_vec();
            let state = host
                .cross_window_drag_mut()
                .get_or_insert_with(|| CrossWindowTabDrag::begin(source_window, payload));
            state.drag = Some(payload);
            if let Some(cursor_px) = cursor_px {
                state.update_cursor(&windows, cursor_px);
            }
            if primary_down {
                Self::show_floating_drag_preview(host, ctx, None);
                for window in host.tabs().windows() {
                    ctx.request_repaint_of(window.id.viewport_id());
                }
                return;
            }
        } else if let Some(nav_drag) = active_nav_payload {
            let source_window = nav_drag
                .source_tab
                .and_then(|id| host.tabs().tab_window(id))
                .unwrap_or_else(|| host.tabs().active_window());
            let windows = host.tabs().windows().to_vec();
            ctx.data_mut(|data| {
                data.insert_temp(nav_drag_storage, nav_drag.clone());
                data.remove::<ShellCustomNavigationDrag>(custom_nav_storage);
            });
            host.clear_custom_navigation_drag(ctx);
            let state = host
                .cross_window_drag_mut()
                .get_or_insert_with(|| CrossWindowTabDrag::begin_navigation(source_window));
            state.drag = None;
            if let Some(cursor_px) = cursor_px {
                state.update_cursor(&windows, cursor_px);
            }
            if primary_down {
                Self::show_floating_drag_preview(
                    host,
                    ctx,
                    Some((&nav_drag.icon, nav_drag.title.as_str())),
                );
                for window in host.tabs().windows() {
                    ctx.request_repaint_of(window.id.viewport_id());
                }
                return;
            }
        } else if let Some(custom_drag) = active_custom_payload {
            let windows = host.tabs().windows().to_vec();
            ctx.data_mut(|data| {
                data.remove::<ShellNavigationDrag<R>>(nav_drag_storage);
                data.insert_temp(custom_nav_storage, custom_drag.clone());
            });
            let state = host.cross_window_drag_mut().get_or_insert_with(|| {
                CrossWindowTabDrag::begin_navigation(custom_drag.source_window)
            });
            state.drag = None;
            if let Some(cursor_px) = cursor_px {
                state.update_cursor(&windows, cursor_px);
            }
            if primary_down {
                Self::show_floating_drag_preview(
                    host,
                    ctx,
                    Some((&custom_drag.icon, custom_drag.title.as_str())),
                );
                for window in host.tabs().windows() {
                    ctx.request_repaint_of(window.id.viewport_id());
                }
                return;
            }
        } else if host.cross_window_drag().is_some() {
            let windows = host.tabs().windows().to_vec();
            if let Some(cursor_px) = cursor_px
                && let Some(state) = host.cross_window_drag_mut().as_mut()
            {
                state.update_cursor(&windows, cursor_px);
            }
        } else {
            ctx.data_mut(|data| {
                data.remove::<ShellNavigationDrag<R>>(nav_drag_storage);
                data.remove::<ShellCustomNavigationDrag>(custom_nav_storage);
            });
            host.clear_custom_navigation_drag(ctx);
            return;
        }

        let Some(state) = host.cross_window_drag_mut().take() else {
            return;
        };
        let (saved_nav, saved_custom) = ctx.data_mut(|data| {
            let nav = data.get_temp::<ShellNavigationDrag<R>>(nav_drag_storage);
            data.remove::<ShellNavigationDrag<R>>(nav_drag_storage);
            let custom = data.get_temp::<ShellCustomNavigationDrag>(custom_nav_storage);
            data.remove::<ShellCustomNavigationDrag>(custom_nav_storage);
            (nav, custom)
        });

        if let Some(drag) = state.drag {
            if let Some(target) = state.hovered_target {
                let _ = DragAndDrop::take_payload::<PortalTabDrag>(ctx);
                let moving = drag.tabs(host.tabs());
                if !moving.is_empty() {
                    if target.join {
                        host.tabs_mut().move_tabs_to_pane(&moving, target.pane);
                    } else {
                        host.tabs_mut()
                            .split_tabs(&moving, target.pane, target.side);
                    }
                    host.on_tabs_changed();
                    host.on_active_context_changed();
                    ctx.send_viewport_cmd_to(target.window.viewport_id(), ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            } else if state.outside_all_windows && state.left_source_window {
                let moving = drag.tabs(host.tabs());
                if host.tabs().can_tear_off(&moving) {
                    let _ = DragAndDrop::take_payload::<PortalTabDrag>(ctx);
                    let position = state.tear_off_position_points(host.tabs().windows());
                    let size = host
                        .tabs()
                        .window(state.source_window)
                        .and_then(|window| window.inner_rect.map(|rect| rect.size()))
                        .unwrap_or(PortalWindow::DEFAULT_SECONDARY_SIZE);
                    if host
                        .tabs_mut()
                        .tear_off_tabs(&moving, position, size)
                        .is_some()
                    {
                        host.on_tabs_changed();
                        host.on_active_context_changed();
                        ctx.request_repaint();
                    }
                }
            }
        } else if let Some(nav_drag) = saved_nav {
            if let Some(target) = state.hovered_target {
                let _ = DragAndDrop::take_payload::<ShellNavigationDrag<R>>(ctx);
                if target.join {
                    host.tabs_mut().open_in_pane(nav_drag.target, target.pane);
                } else {
                    host.tabs_mut()
                        .open_in_split(nav_drag.target, target.pane, target.side);
                }
                host.on_tabs_changed();
                host.on_active_context_changed();
                ctx.send_viewport_cmd_to(target.window.viewport_id(), ViewportCommand::Focus);
                ctx.request_repaint();
            } else if state.outside_all_windows && state.left_source_window {
                let _ = DragAndDrop::take_payload::<ShellNavigationDrag<R>>(ctx);
                let position = state.tear_off_position_points(host.tabs().windows());
                let size = host
                    .tabs()
                    .window(state.source_window)
                    .and_then(|window| window.inner_rect.map(|rect| rect.size()))
                    .unwrap_or(PortalWindow::DEFAULT_SECONDARY_SIZE);
                host.tabs_mut()
                    .open_in_new_window(nav_drag.target, position, size);
                host.on_tabs_changed();
                host.on_active_context_changed();
                ctx.request_repaint();
            }
        } else if saved_custom.is_some() {
            if let Some(target) = state.hovered_target {
                if host.complete_custom_navigation_drag(ctx, Some(target), None, Vec2::ZERO) {
                    host.on_tabs_changed();
                    host.on_active_context_changed();
                    ctx.send_viewport_cmd_to(target.window.viewport_id(), ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            } else if state.outside_all_windows && state.left_source_window {
                let position = state.tear_off_position_points(host.tabs().windows());
                let size = host
                    .tabs()
                    .window(state.source_window)
                    .and_then(|window| window.inner_rect.map(|rect| rect.size()))
                    .unwrap_or(PortalWindow::DEFAULT_SECONDARY_SIZE);
                if host.complete_custom_navigation_drag(ctx, None, position, size) {
                    host.on_tabs_changed();
                    host.on_active_context_changed();
                    ctx.request_repaint();
                }
            } else {
                host.clear_custom_navigation_drag(ctx);
            }
        }
    }

    fn show_floating_drag_preview<H, R, M>(
        host: &H,
        ctx: &Context,
        nav_preview: Option<(&ShellIcon, &str)>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let Some(cross) = host.cross_window_drag() else {
            return;
        };
        if !cross.outside_all_windows && cross.hovered_target.is_none() {
            return;
        }
        let windows = host.tabs().windows();
        // Only spawn an OS overlay viewport when running inside a native window reporting OS bounds.
        if !windows.iter().any(|window| window.outer_rect.is_some()) {
            return;
        }
        let Some(position) = cross.preview_position_points(windows) else {
            return;
        };

        let (icon, title, badge): (ShellIcon, String, Option<String>) =
            if let Some((icon, title)) = nav_preview {
                let badge = if let Some(target) = cross.hovered_target {
                    Some(if target.join {
                        format!("→ {}", target.window.label())
                    } else {
                        format!("→ {} (split)", target.window.label())
                    })
                } else {
                    Some("→ New window".to_owned())
                };
                (icon.clone(), title.to_owned(), badge)
            } else if let Some(drag) = cross.drag {
                let tabs = host.tabs();
                let dragging = drag.tabs(tabs);
                let Some(tab) = drag
                    .tab_id()
                    .or_else(|| dragging.first().copied())
                    .and_then(|id| tabs.tab(id))
                else {
                    return;
                };
                let icon = host.route_icon(Some(tab.id), tab.target());
                let mut title = host.route_title(Some(tab.id), tab.target()).into_owned();
                if dragging.len() > 1 {
                    title.push_str(&format!(" (+{})", dragging.len() - 1));
                }
                let badge = if let Some(target) = cross.hovered_target {
                    Some(if target.join {
                        format!("→ {}", target.window.label())
                    } else {
                        format!("→ {} (split)", target.window.label())
                    })
                } else if cross.outside_all_windows && tabs.can_tear_off(&dragging) {
                    Some("→ New window".to_owned())
                } else {
                    None
                };
                (icon, title, badge)
            } else {
                return;
            };

        let Some(badge) = badge else {
            return;
        };
        let preview_id = ViewportId::from_hash_of("portal-floating-drag-preview");
        let estimated_width = ((title.chars().count() + badge.chars().count()) as f32 * 7.6 + 56.0)
            .clamp(170.0, 360.0);
        let size = Vec2::new(estimated_width, 34.0);
        let builder = ViewportBuilder::default()
            .with_title("Drag preview")
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_inner_size(size)
            .with_position(position);
        ctx.send_viewport_cmd_to(preview_id, ViewportCommand::OuterPosition(position));
        ctx.show_viewport_immediate(preview_id, builder, |ui, _class| {
            let palette = ShellThemeResource::active(ui).palette;
            CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(palette.chrome_bar_color())
                        .stroke(Stroke::new(1.5, palette.accent_color()))
                        .inner_margin(Margin::symmetric(10, 6)),
                )
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let tint = palette.text_color();
                        icon.add_inline(ui, Vec2::splat(16.0), tint);
                        ui.add(eframe::egui::Label::new(RichText::new(&title).strong()).truncate());
                        ui.colored_label(palette.accent_color(), &badge);
                    });
                });
        });
    }

    pub fn handle_tab_shortcuts<H, R, M>(host: &mut H, ui: &mut Ui)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let active = host.tabs().active_id();
        let action = ui.input_mut(|input| {
            if input.consume_shortcut(&REOPEN_TAB_SHORTCUT) {
                Some(PortalTabAction::Reopen)
            } else if input.consume_shortcut(&NEW_TAB_SHORTCUT) {
                Some(PortalTabAction::Open)
            } else if input.consume_shortcut(&DUPLICATE_TAB_SHORTCUT) {
                Some(PortalTabAction::Duplicate(active))
            } else if input.consume_shortcut(&CLOSE_TAB_SHORTCUT) {
                Some(PortalTabAction::Close(active))
            } else if input.consume_shortcut(&REFRESH_TAB_SHORTCUT) {
                Some(PortalTabAction::Refresh(active))
            } else {
                // egui may match Ctrl+Tab even with Shift held.
                let backwards = input.consume_key(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Tab);
                if !backwards && !input.consume_key(Modifiers::CTRL, Key::Tab) {
                    return None;
                }
                let tab = host.tabs().adjacent_tab(backwards)?;
                Some(PortalTabAction::Select(tab, Modifiers::NONE))
            }
        });
        if let Some(action) = action {
            host.apply_tab_action(ui, action);
        }
    }

    pub fn handle_sidebar_shortcuts<H, R, M>(host: &mut H, ui: &Ui)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if ui.input_mut(|input| {
            consume_exact_shortcut(input, &Self::TOGGLE_NAVIGATION_BARS_SHORTCUT)
        }) {
            host.tabs_mut().toggle_navigation_bars();
            ui.ctx().request_repaint();
        }
        let (tabs_vertical, tabs_horizontal, resource_vertical, resource_horizontal) = ui
            .input_mut(|input| {
                (
                    consume_exact_shortcut(input, &host.vertical_tabs_shortcut()),
                    consume_exact_shortcut(input, &Self::TOGGLE_TABS_HORIZONTAL_SHORTCUT),
                    consume_exact_shortcut(input, &Self::TOGGLE_RESOURCE_NAV_VERTICAL_SHORTCUT),
                    consume_exact_shortcut(input, &Self::TOGGLE_RESOURCE_NAV_HORIZONTAL_SHORTCUT),
                )
            });
        if !(tabs_vertical || tabs_horizontal || resource_vertical || resource_horizontal) {
            return;
        }
        let pane = host.tabs().active_pane();
        if tabs_vertical || tabs_horizontal {
            let mut sidebar = host.tabs().pane_tabs_rail(pane);
            if tabs_vertical {
                sidebar.toggle_vertical();
            } else {
                sidebar.toggle_horizontal();
            }
            host.tabs_mut().set_pane_tabs_rail(pane, sidebar);
        }
        if resource_vertical || resource_horizontal {
            let mut sidebar = host.tabs().pane_resource_navigation(pane);
            if resource_vertical {
                sidebar.toggle_vertical();
            } else {
                sidebar.toggle_horizontal();
            }
            host.tabs_mut().set_pane_resource_navigation(pane, sidebar);
        }
        ui.ctx().request_repaint();
    }

    pub fn show_tabs_bar<H, R, M>(host: &mut H, ui: &mut Ui, pane: PortalPaneId)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let mut sidebar = host.tabs().pane_tabs_rail(pane);
        let mut action = None;
        let rail_fill = ShellThemeResource::active(ui).palette.chrome_bar_color();
        sidebar.show(
            ui,
            Id::new(("portal_vertical_tabs", pane)),
            "browser tabs",
            188.0,
            Frame::new().fill(rail_fill).inner_margin(Margin::same(6)),
            |ui, expanded| {
                ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                Self::show_pinned_tabs(host, ui, pane, &mut action);
                let list_bounds = ui.available_rect_before_wrap();
                let list = ScrollArea::vertical()
                    .id_salt("portal-tab-order")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Self::show_regular_tabs(host, ui, pane, expanded, &mut action);
                        let end_y = ui.cursor().top();
                        ui.separator();
                        Self::show_new_tab_button(host, ui, pane, expanded, &mut action);
                        end_y
                    });
                if let Some(drop) = PortalTabDrag::drop_at_end(
                    ui,
                    list.inner_rect.intersect(list_bounds),
                    list.inner,
                    host.tabs(),
                    pane,
                ) {
                    action = Some(drop);
                }
            },
        );
        host.tabs_mut().set_pane_tabs_rail(pane, sidebar);
        if let Some(action) = action {
            host.apply_tab_action(ui, action);
        }
    }

    fn show_pinned_tabs<H, R, M>(
        host: &H,
        ui: &mut Ui,
        pane: PortalPaneId,
        action: &mut Option<PortalTabAction>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let mut pinned = host
            .tabs()
            .iter_in_pane(pane)
            .take_while(|(_, tab, _)| tab.pinned)
            .peekable();
        if pinned.peek().is_some() {
            ScrollArea::vertical()
                .id_salt("pinned-portal-tabs")
                .auto_shrink([false, true])
                .max_height((ui.available_height() / 3.0).clamp(0.0, 102.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (_, tab, active) in pinned {
                            Self::show_tab_button(
                                host,
                                ui,
                                tab,
                                active,
                                false,
                                Vec2::splat(30.0),
                                action,
                            );
                        }
                    });
                });
            ui.separator();
        }
    }

    fn show_regular_tabs<H, R, M>(
        host: &H,
        ui: &mut Ui,
        pane: PortalPaneId,
        expanded: bool,
        action: &mut Option<PortalTabAction>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let tabs = host.tabs();
        let active_group = tabs
            .pane_active(pane)
            .and_then(|id| tabs.tab(id))
            .and_then(|tab| tab.group);
        let mut previous_group = None;
        for (_, tab, active) in tabs.iter_in_pane(pane).skip_while(|(_, tab, _)| tab.pinned) {
            let group = tab.group.and_then(|id| tabs.group(id));
            if let Some(group) = group
                && tab.group != previous_group
            {
                show_tab_group_header(
                    ui,
                    group,
                    tab.id,
                    expanded,
                    active_group == Some(group.id),
                    tabs,
                    action,
                );
            }
            previous_group = tab.group;
            if group.is_some_and(|group| group.collapsed) {
                continue;
            }
            ui.push_id(("regular-row", tab.id), |ui| {
                ui.horizontal(|ui| {
                    let row_rect = Rect::from_min_size(
                        ui.available_rect_before_wrap().min,
                        Vec2::new(ui.available_width(), 32.0),
                    );
                    if let Some(group) = group {
                        ui.painter().rect_filled(
                            Rect::from_min_size(row_rect.min, Vec2::new(2.0, row_rect.height())),
                            1.0,
                            group.color,
                        );
                        ui.add_space(3.0);
                    }
                    let close_id = ui.make_persistent_id("close_tab");
                    let show_close = expanded
                        && !DragAndDrop::has_payload_of_type::<PortalTabDrag>(ui.ctx())
                        && (active
                            || ui.rect_contains_pointer(row_rect)
                            || ui.memory(|memory| memory.has_focus(close_id)));
                    let close_width = if show_close {
                        26.0 + ui.spacing().item_spacing.x
                    } else {
                        0.0
                    };
                    let size = Vec2::new(
                        (ui.available_width() - close_width).max(0.0),
                        row_rect.height(),
                    );
                    Self::show_tab_button(host, ui, tab, active, expanded, size, action);
                    if show_close {
                        let title = host.route_title(Some(tab.id), tab.target());
                        if tab_close_button(ui, close_id, title.as_ref(), row_rect.height()) {
                            *action = Some(PortalTabAction::Close(tab.id));
                        }
                    }
                });
            });
        }
    }

    fn show_tab_button<H, R, M>(
        host: &H,
        ui: &mut Ui,
        tab: &PortalTab<R, M>,
        active: bool,
        labels_visible: bool,
        size: Vec2,
        action: &mut Option<PortalTabAction>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let tabs = host.tabs();
        ui.push_id(("tab", tab.id), |ui| {
            let title = host.route_title(Some(tab.id), tab.target());
            let selected = tabs.is_selected(tab.id);
            let icon = host.route_icon(Some(tab.id), tab.target());
            let is_dragging = DragAndDrop::payload::<PortalTabDrag>(ui.ctx()).is_some_and(|drag| {
                drag.tab_id() == Some(tab.id)
                    || matches!(*drag, PortalTabDrag::Tabs(anchor) if selected && tabs.is_selected(anchor))
            });
            let response = ui
                .scope(|ui| {
                    if is_dragging {
                        ui.set_opacity(0.0);
                    }
                    match icon {
                        ShellIcon::Image(source) => {
                            let image = Image::new(source).fit_to_exact_size(Vec2::splat(16.0));
                            let mut button = if labels_visible {
                                let label = RichText::new(title.as_ref());
                                let label = if tab.preview { label.italics() } else { label };
                                Button::selectable(active || selected, (image, label, Atom::grow()))
                                    .gap(8.0)
                                    .truncate()
                            } else {
                                Button::selectable(active || selected, image)
                            };
                            if selected && !active {
                                button = button
                                    .fill(ui.visuals().selection.bg_fill.gamma_multiply(0.5));
                            }
                            ui.add_sized(size, button.min_size(size).sense(Sense::click_and_drag()))
                        }
                        icon @ (ShellIcon::Vector(_) | ShellIcon::Glyph(_)) => {
                            let (rect, response) =
                                ui.allocate_exact_size(size, Sense::click_and_drag());
                            let visuals = ui.style().interact_selectable(&response, active || selected);
                            let fill = if selected && !active {
                                ui.visuals().selection.bg_fill.gamma_multiply(0.5)
                            } else if active || response.hovered() || response.has_focus() {
                                visuals.bg_fill
                            } else {
                                Color32::TRANSPARENT
                            };
                            if fill != Color32::TRANSPARENT {
                                ui.painter().rect_filled(rect, visuals.corner_radius, fill);
                            }
                            let tint = visuals.text_color();
                            if labels_visible {
                                let icon_rect = Rect::from_center_size(
                                    rect.left_center() + Vec2::new(14.0, 0.0),
                                    Vec2::splat(16.0),
                                );
                                icon.paint_at(ui, icon_rect, tint);
                                let text_left = rect.left() + 28.0;
                                let clip = Rect::from_min_max(
                                    eframe::egui::pos2(text_left, rect.top()),
                                    eframe::egui::pos2((rect.right() - 6.0).max(text_left), rect.bottom()),
                                );
                                let label = if tab.preview {
                                    RichText::new(title.as_ref()).italics().color(tint)
                                } else {
                                    RichText::new(title.as_ref()).color(tint)
                                };
                                let galley = WidgetText::from(label).into_galley(
                                    ui,
                                    Some(TextWrapMode::Truncate),
                                    clip.width().max(0.0),
                                    TextStyle::Button,
                                );
                                let pos = eframe::egui::pos2(
                                    clip.left(),
                                    rect.center().y - galley.size().y * 0.5,
                                );
                                ui.painter()
                                    .with_clip_rect(clip)
                                    .galley(pos, galley, tint);
                            } else {
                                let icon_rect =
                                    Rect::from_center_size(rect.center(), Vec2::splat(16.0));
                                icon.paint_at(ui, icon_rect, tint);
                            }
                            response.widget_info(|| {
                                WidgetInfo::selected(
                                    WidgetType::Button,
                                    response.enabled(),
                                    active || selected,
                                    title.as_ref(),
                                )
                            });
                            response
                        }
                    }
                })
                .inner;
            let response = if is_dragging {
                response
            } else {
                response.tooltip_above(title.as_ref())
            };
            if !labels_visible {
                response.widget_info(|| {
                    WidgetInfo::selected(
                        WidgetType::Button,
                        response.enabled(),
                        active || selected,
                        title.as_ref(),
                    )
                });
            }
            if response.drag_started() {
                let drag = if tabs.dragged_tabs(tab.id).len() > 1 {
                    PortalTabDrag::Tabs(tab.id)
                } else if tab.pinned {
                    PortalTabDrag::PinnedTab(tab.id)
                } else {
                    PortalTabDrag::Tab(tab.id)
                };
                response.dnd_set_drag_payload(drag);
            }
            if response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
            if let Some(drop) = PortalTabDrag::drop_on_tab(ui, &response, tab, tabs) {
                *action = Some(drop);
            }
            if response.clicked() {
                let modifiers = ui.input(|input| input.modifiers);
                *action = Some(if tab.preview && response.double_clicked() && !modifiers.any() {
                    PortalTabAction::KeepOpen(tab.id)
                } else {
                    PortalTabAction::Select(tab.id, modifiers)
                });
            }
            if response.middle_clicked() {
                *action = Some(PortalTabAction::Close(tab.id));
            }
            let can_refresh = host.can_refresh(tab.id, tab.target());
            response.context_menu(|ui| {
                show_portal_tab_menu(ui, tabs, tab, can_refresh, action);
                host.show_tab_context_actions(ui,tab.id,tab.target());
            });
        });
    }

    pub fn show_tab_drag_preview<H, R, M>(host: &H, ui: &mut Ui)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if let Some(cross) = host.cross_window_drag()
            && (cross.outside_all_windows || cross.hovered_target.is_some())
            && host
                .tabs()
                .windows()
                .iter()
                .any(|window| window.outer_rect.is_some())
        {
            return;
        }
        let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) else {
            return;
        };
        let tabs = host.tabs();
        if let Some(drag) = DragAndDrop::payload::<PortalTabDrag>(ui.ctx()) {
            let dragging = drag.tabs(tabs);
            let Some(tab) = drag
                .tab_id()
                .or_else(|| dragging.first().copied())
                .and_then(|id| tabs.tab(id))
            else {
                return;
            };
            Area::new(Id::new(("portal-tab-drag-preview", tab.id)))
                .order(Order::Tooltip)
                .current_pos(pointer + Vec2::new(12.0, 10.0))
                .interactable(false)
                .fade_in(false)
                .show(ui, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let icon = host.route_icon(Some(tab.id), tab.target());
                            let tint = ui.visuals().text_color();
                            icon.add_inline(ui, Vec2::splat(16.0), tint);
                            let title = RichText::new(host.route_title(Some(tab.id), tab.target()));
                            ui.label(if tab.preview { title.italics() } else { title });
                            if dragging.len() > 1 {
                                ui.label(format!("{} tabs", dragging.len()));
                            }
                            if let Some(cross) = host.cross_window_drag() {
                                if let Some(target) = cross.hovered_target {
                                    ui.weak(format!("→ {}", target.window.label()));
                                } else if cross.outside_all_windows && tabs.can_tear_off(&dragging)
                                {
                                    ui.weak("→ New window");
                                }
                            }
                        });
                    });
                });
            return;
        }
        if let Some(drag) = DragAndDrop::payload::<ShellNavigationDrag<R>>(ui.ctx()) {
            Area::new(Id::new("portal-nav-drag-preview"))
                .order(Order::Tooltip)
                .current_pos(pointer + Vec2::new(12.0, 10.0))
                .interactable(false)
                .fade_in(false)
                .show(ui, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let tint = ui.visuals().text_color();
                            drag.icon.add_inline(ui, Vec2::splat(16.0), tint);
                            ui.label(&drag.title);
                            if let Some(cross) = host.cross_window_drag() {
                                if let Some(target) = cross.hovered_target {
                                    ui.weak(format!("→ {}", target.window.label()));
                                } else if cross.outside_all_windows {
                                    ui.weak("→ New window");
                                }
                            }
                        });
                    });
                });
            return;
        }
        host.show_extra_drag_preview(ui, pointer);
    }

    fn show_new_tab_button<H, R, M>(
        host: &H,
        ui: &mut Ui,
        pane: PortalPaneId,
        expanded: bool,
        action: &mut Option<PortalTabAction>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let shortcut = ui.ctx().format_shortcut(&NEW_TAB_SHORTCUT);
        let button = if expanded {
            let button = Button::new(("+", "New tab")).truncate();
            if ui.available_width() >= 130.0 {
                button.shortcut_text(shortcut.as_str())
            } else {
                button
            }
        } else {
            Button::new("+")
        };
        let response = ui
            .add_sized(
                [ui.available_width(), 32.0],
                button.frame_when_inactive(false),
            )
            .tooltip_above(format!("New tab ({shortcut})"));
        if !expanded {
            response.widget_info(|| {
                WidgetInfo::labeled(WidgetType::Button, response.enabled(), "New tab")
            });
        }
        if response.clicked() {
            *action = Some(PortalTabAction::OpenInPane(pane));
            ui.scroll_to_cursor(Some(Align::Max));
        }
        response.context_menu(|ui| show_reopen_tab_item(ui, host.tabs(), action));
    }

    pub fn apply_default_tab_action<H, R, M>(host: &mut H, ui: &mut Ui, action: PortalTabAction)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        match action {
            PortalTabAction::Open => {
                host.tabs_mut().open_new_tab();
            }
            PortalTabAction::OpenInPane(pane) => {
                if let Some(index) = host
                    .tabs()
                    .pane_active(pane)
                    .and_then(|tab| host.tabs().index_of(tab))
                {
                    host.tabs_mut().select(index);
                    host.tabs_mut().open_new_tab();
                }
            }
            PortalTabAction::OpenBelow(tab) => host.tabs_mut().new_tab_below(tab),
            PortalTabAction::OpenInGroup(group) => host.tabs_mut().open_in_group(group),
            PortalTabAction::Select(tab, modifiers) => {
                host.tabs_mut().select_from_rail(tab, modifiers);
            }
            PortalTabAction::KeepOpen(tab) => {
                if let Some(index) = host.tabs().index_of(tab) {
                    host.tabs_mut().keep_open(index);
                }
            }
            PortalTabAction::ExitSplit(tab) => host.tabs_mut().exit_split(tab),
            PortalTabAction::Split(tab, side) => {
                if let Some(pane) = host.tabs().tab(tab).map(|tab| tab.pane) {
                    host.tabs_mut().split_tabs(&[tab], pane, side);
                }
            }
            PortalTabAction::MoveToNewWindow(tab) => {
                let moving = host.tabs().dragged_tabs(tab);
                let size = host
                    .tabs()
                    .tab_window(tab)
                    .and_then(|win| host.tabs().window(win))
                    .and_then(|win| win.inner_rect.map(|rect| rect.size()))
                    .unwrap_or(PortalWindow::DEFAULT_SECONDARY_SIZE);
                let position = host
                    .tabs()
                    .tab_window(tab)
                    .and_then(|win| host.tabs().window(win))
                    .and_then(|win| win.outer_rect.map(|rect| rect.min + Vec2::splat(32.0)));
                let _ = host.tabs_mut().tear_off_tabs(&moving, position, size);
            }
            PortalTabAction::MoveToWindow(tab, destination) => {
                let moving = host.tabs().dragged_tabs(tab);
                host.tabs_mut().move_tabs_to_window(&moving, destination);
                ui.ctx()
                    .send_viewport_cmd_to(destination.viewport_id(), ViewportCommand::Focus);
            }
            PortalTabAction::MergeWindowInto(source, destination) => {
                host.tabs_mut().merge_window_into(source, destination);
                ui.ctx()
                    .send_viewport_cmd_to(destination.viewport_id(), ViewportCommand::Focus);
            }
            PortalTabAction::Refresh(tab) => {
                let target = host.tabs().tab(tab).map(|entry| entry.target().clone());
                if let Some(target) = target {
                    let previous = host.tabs().active_id();
                    host.tabs_mut().set_active_for_render(tab);
                    host.refresh(ui, tab, &target);
                    host.tabs_mut().set_active_for_render(previous);
                }
            }
            PortalTabAction::Duplicate(tab) => host.tabs_mut().duplicate(tab),
            PortalTabAction::Close(tab) => {
                let _ = host.tabs_mut().close_tabs(&[tab]);
            }
            PortalTabAction::CloseOthers(tab) => {
                let others = host.tabs().other_closable_tabs(tab);
                let _ = host.tabs_mut().close_tabs(&others);
            }
            PortalTabAction::CloseBelow(tab) => {
                let below = host.tabs().closable_tabs_below(tab);
                let _ = host.tabs_mut().close_tabs(&below);
            }
            PortalTabAction::CloseGroup(group) => {
                let members = host.tabs().group_members(group);
                let _ = host.tabs_mut().close_tabs(&members);
            }
            PortalTabAction::Reopen => {
                let _ = host.tabs_mut().reopen_closed();
            }
            PortalTabAction::SetPinned(tab, pinned) => host.tabs_mut().set_pinned(tab, pinned),
            PortalTabAction::MoveToTop(tab) => host.tabs_mut().move_to_edge(tab, true),
            PortalTabAction::MoveToBottom(tab) => host.tabs_mut().move_to_edge(tab, false),
            PortalTabAction::MoveBefore(source, target) => {
                host.tabs_mut().move_tab(source, target, true);
            }
            PortalTabAction::MoveAfter(source, target) => {
                host.tabs_mut().move_tab(source, target, false);
            }
            PortalTabAction::MoveOutsideGroups(tab) => host.tabs_mut().move_to_ungrouped_end(tab),
            PortalTabAction::MoveToPane(drag, pane) => {
                let moving = drag.tabs(host.tabs());
                host.tabs_mut().move_tabs_to_pane(&moving, pane);
            }
            PortalTabAction::MoveSelectedBeside {
                anchor,
                target,
                before,
            } => {
                let mut selected = host.tabs().dragged_tabs(anchor);
                if !before {
                    selected.reverse();
                }
                for tab in selected {
                    host.tabs_mut().move_tab(tab, target, before);
                }
            }
            PortalTabAction::MoveSelectedToEnd(anchor) => {
                for tab in host.tabs().dragged_tabs(anchor) {
                    host.tabs_mut().move_to_ungrouped_end(tab);
                }
            }
            PortalTabAction::MoveGroup(group, target, before) => {
                host.tabs_mut().move_group(group, target, before);
            }
            PortalTabAction::MoveGroupToEnd(group) => host.tabs_mut().move_group_to_end(group),
            PortalTabAction::GroupWith(source, target) => {
                host.tabs_mut().group_tabs(source, target);
            }
            PortalTabAction::CreateGroup(tab) => host.tabs_mut().create_group_for(tab),
            PortalTabAction::MoveToGroup(tab, group) => {
                host.tabs_mut().move_tab_to_group(tab, group);
            }
            PortalTabAction::RemoveFromGroup(tab) => host.tabs_mut().remove_from_group(tab),
            PortalTabAction::Ungroup(group) => host.tabs_mut().ungroup(group),
            PortalTabAction::ToggleGroup(group) => host.tabs_mut().toggle_group(group),
            PortalTabAction::RenameGroup(group, name) => {
                host.tabs_mut().set_group_name(group, name)
            }
            PortalTabAction::SetGroupColor(group, color) => {
                host.tabs_mut().set_group_color(group, color);
            }
        }
        host.on_tabs_changed();
        host.on_active_context_changed();
        ui.ctx().request_repaint();
    }

    pub fn apply_default_tab_open<H, R, M>(host: &mut H, ui: &mut Ui, open: ShellTabOpen<R>) -> bool
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let navigated = match open {
            ShellTabOpen::Current(target) => host.tabs_mut().open(target),
            ShellTabOpen::Background(target) => {
                host.tabs_mut().open_background(target);
                false
            }
            ShellTabOpen::Split { target, side } => {
                let pane = host.tabs().active_pane();
                host.tabs_mut().open_in_split(target, pane, side);
                true
            }
        };
        host.on_tabs_changed();
        host.on_active_context_changed();
        ui.ctx().request_repaint();
        navigated
    }

    pub fn handle_default_history_input<H, R, M>(host: &mut H, ui: &Ui)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let split = host.tabs().is_split();
        let (back, forward) = ui.input_mut(|input| {
            let back = input.consume_key(Modifiers::ALT, Key::ArrowLeft)
                || (!split && input.pointer.button_pressed(PointerButton::Extra1));
            let forward = input.consume_key(Modifiers::ALT, Key::ArrowRight)
                || (!split && input.pointer.button_pressed(PointerButton::Extra2));
            (back, forward)
        });
        let moved = (back && host.tabs_mut().back()) || (forward && host.tabs_mut().forward());
        if moved {
            host.on_tabs_changed();
            host.on_active_context_changed();
        }
    }

    pub fn handle_default_pane_history_buttons<H, R, M>(host: &mut H, ui: &Ui, tab: PortalTabId)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if !host.shortcuts_enabled()
            || !host.tabs().is_split()
            || !ui.rect_contains_pointer(ui.max_rect())
        {
            return;
        }
        let (back, forward) = ui.input(|input| {
            (
                input.pointer.button_pressed(PointerButton::Extra1),
                input.pointer.button_pressed(PointerButton::Extra2),
            )
        });
        if (back || forward)
            && let Some(index) = host.tabs().index_of(tab)
        {
            host.tabs_mut().select(index);
            if back {
                host.tabs_mut().back();
            } else {
                host.tabs_mut().forward();
            }
            host.on_tabs_changed();
            host.on_active_context_changed();
        }
    }

    pub fn show_default_omnibar<H, R, M>(
        host: &mut H,
        ui: &mut Ui,
        window_id: PortalWindowId,
        focused: bool,
    ) -> Rect
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let tab_id = host.tabs().active_id();
        let target = host.tabs().active().clone();
        let prefs = host.tabs().navigation;
        let active_theme = ShellThemeResource::active(ui);
        let fill = active_theme.palette.chrome_bar_color();
        let toolbar = Panel::top(ui.make_persistent_id("portal_browser_toolbar"))
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(6, 3)),
            )
            .show(ui, |ui| {
                let state_id = Id::new(("shell-omnibar", tab_id));
                let mut state = ui
                    .data_mut(|d| d.remove_temp::<ShellOmnibarState>(state_id))
                    .unwrap_or_default();
                if focused {
                    state.handle_shortcuts(ui);
                }

                let appearance = ShellAppearancePreferences::load(ui.ctx());
                let hovered = ui.rect_contains_pointer(ui.max_rect());
                let show = |key: &str, default: UiElementVisibility| {
                    appearance
                        .effective_visibility_by_key(
                            key,
                            default,
                            window_id,
                            Some(tab_id),
                            Some(&prefs),
                        )
                        .is_inline(hovered)
                };
                let can_refresh = prefs.refresh && host.can_refresh(tab_id, &target);
                let history_route = host.history_route();
                let (visits, current) = host.tabs().history();
                let can_back = current > 0;
                let can_forward = current + 1 < visits.len();
                let height = PortalBrowserControl::SIZE;
                let mut clicked_control = None;
                let mut submitted_query = None;

                ui.horizontal_wrapped(|ui| {
                    ui.set_min_height(height);
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    ui.spacing_mut().interact_size.y = height;
                    for (control, visible, enabled) in [
                        (
                            PortalBrowserControl::Back,
                            show("toolbar.back", UiElementVisibility::Always),
                            can_back,
                        ),
                        (
                            PortalBrowserControl::Forward,
                            show("toolbar.forward", UiElementVisibility::Always),
                            can_forward,
                        ),
                        (
                            PortalBrowserControl::Refresh,
                            show("toolbar.refresh", UiElementVisibility::Always),
                            can_refresh,
                        ),
                        (
                            PortalBrowserControl::Home,
                            show("toolbar.home", UiElementVisibility::Hidden),
                            target != R::home(),
                        ),
                    ] {
                        if visible {
                            let response = control.show(
                                ui,
                                enabled,
                                host.tabs(),
                                history_route.clone(),
                                |route| {
                                    (
                                        host.route_title(None, route).into_owned(),
                                        host.route_icon(None, route),
                                    )
                                },
                            );
                            if response.clicked() || response.middle_clicked() {
                                clicked_control = Some((control, response));
                            }
                        }
                    }

                    let show_address =
                        show("toolbar.address", UiElementVisibility::Always) || state.editing();
                    let show_history = history_route.is_some()
                        && show("toolbar.history", UiElementVisibility::Always);
                    if show_address || show_history {
                        let remaining = ui.available_size_before_wrap().x;
                        let history_width = if show_history {
                            height + ui.spacing().item_spacing.x
                        } else {
                            0.0
                        };
                        let preferred = history_width + if show_address { 160.0 } else { 0.0 };
                        let width = if remaining < preferred {
                            ui.available_width()
                        } else {
                            remaining
                        };
                        ui.allocate_ui_with_layout(
                            Vec2::new(width, height),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                if show_history {
                                    let enabled = history_route.as_ref() != Some(&target);
                                    let response = PortalBrowserControl::History.show(
                                        ui,
                                        enabled,
                                        host.tabs(),
                                        history_route.clone(),
                                        |route| {
                                            (
                                                host.route_title(None, route).into_owned(),
                                                host.route_icon(None, route),
                                            )
                                        },
                                    );
                                    if response.clicked() || response.middle_clicked() {
                                        clicked_control =
                                            Some((PortalBrowserControl::History, response));
                                    }
                                }
                                if show_address && ui.available_width() > 0.0 {
                                    let pill_height = (height - 2.0).max(24.0);
                                    let (pill_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), pill_height),
                                        Sense::hover(),
                                    );
                                    let pill_radius = if active_theme.geometry.omnibar_pill {
                                        (pill_rect.height() * 0.5).round() as u8
                                    } else {
                                        active_theme.geometry.widget_corner_radius
                                    };
                                    let input_id =
                                        ui.make_persistent_id(("shell-omnibar-input", tab_id));
                                    let has_focus = ui.memory(|m| m.has_focus(input_id));
                                    let stroke = if has_focus {
                                        Stroke::new(1.5, active_theme.palette.accent_color())
                                    } else {
                                        Stroke::new(1.0, active_theme.palette.line_color())
                                    };
                                    ui.painter().rect_filled(
                                        pill_rect,
                                        pill_radius,
                                        active_theme.palette.input_bg_color(),
                                    );
                                    let inner_rect = pill_rect.shrink2(Vec2::new(10.0, 1.0));
                                    let mut editor_ui = ui.new_child(
                                        UiBuilder::new()
                                            .id_salt(("shell-omnibar-pill", tab_id))
                                            .max_rect(inner_rect)
                                            .layout(Layout::left_to_right(Align::Center)),
                                    );
                                    editor_ui.shrink_clip_rect(inner_rect);
                                    let mut text = state
                                        .draft
                                        .clone()
                                        .unwrap_or_else(|| host.route_address(&target));
                                    let mut output = TextEdit::singleline(&mut text)
                                        .id(input_id)
                                        .hint_text(host.omnibar_hint())
                                        .font(if state.draft.is_none() {
                                            TextStyle::Monospace
                                        } else {
                                            TextStyle::Body
                                        })
                                        .frame(Frame::NONE)
                                        .margin(Margin::symmetric(2, 0))
                                        .vertical_align(Align::Center)
                                        .desired_width(editor_ui.available_width())
                                        .min_size(Vec2::new(0.0, (pill_height - 2.0).max(18.0)))
                                        .show(&mut editor_ui);
                                    let edit = &output.response;
                                    if state.focus_requested
                                        || (edit.gained_focus() && state.draft.is_none())
                                    {
                                        if state.focus_requested {
                                            edit.request_focus();
                                            state.focus_requested = false;
                                        }
                                        if state.draft.is_none() {
                                            state.draft = Some(host.route_address(&target));
                                        }
                                        let len = text.chars().count();
                                        output.state.cursor.set_char_range(Some(
                                            CCursorRange::two(CCursor::new(0), CCursor::new(len)),
                                        ));
                                        std::mem::take(&mut output.state)
                                            .store(editor_ui.ctx(), edit.id);
                                    }
                                    if edit.changed() {
                                        state.draft = Some(text.clone());
                                        state.error = None;
                                    }
                                    if edit.has_focus()
                                        && editor_ui.input_mut(|i| {
                                            i.consume_key(Modifiers::NONE, Key::Escape)
                                        })
                                    {
                                        state.cancel();
                                        edit.surrender_focus();
                                    } else if edit.lost_focus()
                                        && editor_ui.input(|i| i.key_pressed(Key::Enter))
                                    {
                                        submitted_query = Some(text);
                                    } else if edit.lost_focus() && state.error.is_none() {
                                        state.draft = None;
                                    }
                                    ui.painter().rect_stroke(
                                        pill_rect,
                                        pill_radius,
                                        stroke,
                                        StrokeKind::Inside,
                                    );
                                }
                            },
                        );
                    }
                });

                if let Some(query) = submitted_query {
                    match host.resolve_omnibar(&query) {
                        ShellOmnibarResolution::Navigate(route) => {
                            state.cancel();
                            host.tabs_mut().navigate_current(route);
                            host.on_tabs_changed();
                            host.on_active_context_changed();
                            ui.ctx().request_repaint();
                        }
                        ShellOmnibarResolution::OpenNewTab(route) => {
                            state.cancel();
                            host.tabs_mut().open_kept(route);
                            host.on_tabs_changed();
                            host.on_active_context_changed();
                            ui.ctx().request_repaint();
                        }
                        ShellOmnibarResolution::Error(message) => {
                            state.error = Some(message);
                        }
                        ShellOmnibarResolution::NoOp => {
                            state.cancel();
                        }
                    }
                }

                if let Some(error) = &state.error
                    && ui
                        .horizontal_wrapped(|ui| {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                            ui.small_button("Dismiss").clicked()
                        })
                        .inner
                {
                    state.error = None;
                }

                if state.draft.is_some() || state.error.is_some() || state.focus_requested {
                    ui.data_mut(|d| d.insert_temp(state_id, state));
                }

                if let Some((control, response)) = clicked_control {
                    if !matches!(control, PortalBrowserControl::Refresh)
                        && ShellTabOpen::<R>::opens_in_background(&response)
                    {
                        if let Some(dest) = control.destination(host.tabs(), history_route) {
                            host.tabs_mut().open_background(dest);
                            host.on_tabs_changed();
                        }
                    } else {
                        match control {
                            PortalBrowserControl::Back => {
                                if host.tabs_mut().back() {
                                    host.on_tabs_changed();
                                    host.on_active_context_changed();
                                }
                            }
                            PortalBrowserControl::Forward => {
                                if host.tabs_mut().forward() {
                                    host.on_tabs_changed();
                                    host.on_active_context_changed();
                                }
                            }
                            PortalBrowserControl::Refresh => {
                                if response.clicked() {
                                    host.refresh(ui, tab_id, &target);
                                }
                            }
                            PortalBrowserControl::Home => {
                                host.tabs_mut().navigate_current(R::home());
                                host.on_tabs_changed();
                                host.on_active_context_changed();
                            }
                            PortalBrowserControl::History => {
                                if let Some(dest) = history_route {
                                    host.tabs_mut().navigate_current(dest);
                                    host.on_tabs_changed();
                                    host.on_active_context_changed();
                                }
                            }
                        }
                    }
                }
            });

        let strings = ShellAppearancePreferences::load(ui.ctx()).strings(window_id, Some(tab_id));
        let actions = PortalNavigationPreferences::default_toolbar_actions(strings);
        let themes_route = host.themes_route();
        let mut menu_open = None;
        PortalNavigationPreferences::toolbar_context_menu_with(
            ui,
            &toolbar.response,
            window_id,
            Some(tab_id),
            &actions,
            |ui| {
                ShellAppearancePreferences::show_theme_and_language_menu(
                    ui,
                    window_id,
                    Some(tab_id),
                );
                if let Some(route) = themes_route.clone() {
                    let button = ui.add(Button::new("Manage themes…").frame_when_inactive(false));
                    if let Some(open) =
                        ShellTabOpen::from_navigation_response(&button, move || route)
                    {
                        ui.close();
                        menu_open = Some(open);
                    }
                }
            },
        );
        if let Some(open) = menu_open {
            host.apply_tab_open(ui, open);
        }
        toolbar.response.rect
    }

    pub fn main_nav_state<H, R, M>(host: &H, pane: PortalPaneId) -> SidebarState
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if host.tabs().navigation.main_per_pane {
            host.tabs().pane_main_navigation(pane)
        } else {
            let window = host.tabs().active_window();
            if window.is_root() {
                host.root_main_navigation()
            } else {
                host.tabs().window_navigation(window)
            }
        }
    }

    pub fn set_main_nav_state<H, R, M>(host: &mut H, pane: PortalPaneId, state: SidebarState)
    where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        if host.tabs().navigation.main_per_pane {
            host.tabs_mut().set_pane_main_navigation(pane, state);
        } else {
            let window = host.tabs().active_window();
            if window.is_root() {
                host.set_root_main_navigation(state);
            } else {
                host.tabs_mut().set_window_navigation(window, state);
            }
        }
    }

    pub fn show_default_main_nav<H, R, M>(
        host: &mut H,
        ui: &mut Ui,
        window_id: PortalWindowId,
        pane: PortalPaneId,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let mut sidebar = Self::main_nav_state(host, pane);
        let sidebar_fill = ShellThemeResource::active(ui).palette.sidebar_color();
        let main_per_pane = host.tabs().navigation.main_per_pane;
        let items = host.main_nav_items(ui, window_id, pane);
        let active_tab = host.tabs().active_id();
        let mut open_action = None;

        sidebar.show(
            ui,
            Id::new(("portal_navigation", main_per_pane.then_some(pane))),
            "main navigation",
            200.0,
            Frame::new().fill(sidebar_fill),
            |ui, expanded| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.spacing_mut().button_padding = Vec2::new(12.0, 8.0);
                ScrollArea::vertical().show(ui, |ui| {
                    let order_id = Id::new("portal_navigation_order");
                    let saved: Vec<String> = ui
                        .ctx()
                        .data_mut(|data| data.get_persisted(order_id))
                        .unwrap_or_default();
                    let (mut reorderable, fixed): (Vec<_>, Vec<_>) =
                        items.into_iter().partition(|item| item.reorderable);
                    reorderable.sort_by_key(|item| {
                        saved
                            .iter()
                            .position(|key| key.as_str() == item.key)
                            .unwrap_or(usize::MAX)
                    });

                    let mut moved = None;
                    for item in &reorderable {
                        let (open, reorder) = ui
                            .push_id(item.key, |ui| {
                                show_main_nav_item(ui, item, expanded, active_tab, Some(order_id))
                            })
                            .inner;
                        if open.is_some() {
                            open_action = open;
                        }
                        if let Some((source_route, before)) = reorder {
                            moved = Some((source_route, item.key, before));
                        }
                    }

                    if let Some((source_route, target_key, before)) = moved
                        && let Some(source_idx) = reorderable
                            .iter()
                            .position(|item| item.route == source_route)
                    {
                        let moved_item = reorderable.remove(source_idx);
                        if let Some(target_idx) =
                            reorderable.iter().position(|item| item.key == target_key)
                        {
                            reorderable.insert(target_idx + usize::from(!before), moved_item);
                            let updated: Vec<_> =
                                reorderable.iter().map(|item| item.key.to_owned()).collect();
                            ui.ctx()
                                .data_mut(|data| data.insert_persisted(order_id, updated));
                        }
                    }

                    if !fixed.is_empty() {
                        ui.add_space(8.0);
                        ui.separator();
                        for item in &fixed {
                            let (open, _) = ui
                                .push_id(item.key, |ui| {
                                    show_main_nav_item(ui, item, expanded, active_tab, None)
                                })
                                .inner;
                            if open.is_some() {
                                open_action = open;
                            }
                        }
                    }
                });
            },
        );
        Self::set_main_nav_state(host, pane, sidebar);
        if let Some(open) = open_action {
            host.apply_tab_open(ui, open);
        }
    }

    pub fn show_default_status_bar<H, R, M>(
        host: &mut H,
        ui: &mut Ui,
        window_id: PortalWindowId,
        pane: Option<PortalPaneId>,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let bar_height = ui.text_style_height(&TextStyle::Body).max(18.0) + 10.0;
        let active_palette = ShellThemeResource::active(ui).palette;
        let fill = active_palette.chrome_bar_color();
        let panel = Panel::bottom(ui.make_persistent_id("portal_status_bar"))
            .resizable(false)
            .exact_size(bar_height)
            .frame(
                Frame::new()
                    .fill(fill)
                    .inner_margin(Margin::symmetric(8, 3)),
            )
            .show(ui, |ui| {
                ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            host.show_status_bar_items(ui, window_id, pane);
                        });
                    });
            });
        let rect = panel.response.rect;
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            Stroke::new(1.0, active_palette.line_color()),
        );
        let tab_id = Some(host.tabs().active_id());
        let strings = ShellAppearancePreferences::load(ui.ctx()).strings(window_id, tab_id);
        let actions = PortalNavigationPreferences::default_status_bar_actions(strings);
        let themes_route = host.themes_route();
        let mut menu_open = None;
        PortalNavigationPreferences::status_bar_context_menu_with(
            ui,
            &panel.response,
            window_id,
            tab_id,
            &actions,
            |ui| {
                ShellAppearancePreferences::show_theme_and_language_menu(ui, window_id, tab_id);
                if let Some(route) = themes_route.clone() {
                    let button = ui.add(Button::new("Manage themes…").frame_when_inactive(false));
                    if let Some(open) =
                        ShellTabOpen::from_navigation_response(&button, move || route)
                    {
                        ui.close();
                        menu_open = Some(open);
                    }
                }
            },
        );
        if let Some(open) = menu_open {
            host.apply_tab_open(ui, open);
        }
    }

    pub fn show_default_pane_content<H, R, M>(
        host: &mut H,
        ui: &mut Ui,
        window_id: PortalWindowId,
        pane: PortalPaneId,
        tab: PortalTabId,
        route: &R,
    ) where
        H: PortalShellHost<R, M>,
        R: PortalRoute + Send + Sync,
        M: PortalTabMetadata<R>,
    {
        let tabs_collapsed = host.tabs().pane_tabs_rail(pane).collapsed_vertically;
        let mut main = Self::main_nav_state(host, pane);
        let has_resource_nav = host.has_resource_nav(route);
        let resource_collapsed = has_resource_nav
            && host
                .tabs()
                .pane_resource_navigation(pane)
                .collapsed_vertically;

        let mut navigated = false;
        let show_breadcrumbs = |host: &mut H, ui: &mut Ui| -> bool {
            if host.tabs().navigation_bars_hidden(pane) {
                return false;
            }
            let visit_action = show_visit_breadcrumbs(
                ui,
                host.tabs(),
                ShellIcon::from_vector(paint_history_icon),
                |visit| host.route_title(Some(tab), visit).into_owned(),
                |visit| host.route_icon(Some(tab), visit),
            );
            match visit_action {
                Some((position, ShellTabOpen::Current(_))) => {
                    if host.tabs_mut().go_to(position) {
                        host.on_tabs_changed();
                        host.on_active_context_changed();
                        ui.ctx().request_repaint();
                        return true;
                    }
                }
                Some((_, open)) => {
                    if host.apply_tab_open(ui, open) {
                        return true;
                    }
                }
                None => {}
            }
            let hierarchy = host.route_hierarchy(route);
            if let Some(open) = show_hierarchy_breadcrumbs(
                ui,
                route,
                &hierarchy,
                |scope| host.route_breadcrumb_title(Some(tab), scope).into_owned(),
                |scope| host.route_icon(Some(tab), scope),
            ) {
                return host.apply_tab_open(ui, open);
            }
            false
        };

        if tabs_collapsed || main.collapsed_vertically || resource_collapsed {
            let mut tabs_rail = host.tabs().pane_tabs_rail(pane);
            let mut resource_rail =
                has_resource_nav.then(|| host.tabs().pane_resource_navigation(pane));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_space(6.0);
                if show_vertical_expand_controls(
                    ui,
                    &mut tabs_rail,
                    &mut main,
                    resource_rail.as_mut(),
                ) {
                    host.tabs_mut().set_pane_tabs_rail(pane, tabs_rail);
                    Self::set_main_nav_state(host, pane, main);
                    if let Some(resource) = resource_rail {
                        host.tabs_mut().set_pane_resource_navigation(pane, resource);
                    }
                }
                ui.vertical(|ui| {
                    navigated = show_breadcrumbs(host, ui);
                });
            });
        } else {
            navigated = show_breadcrumbs(host, ui);
        }

        if navigated || host.tabs().active_id() != tab {
            return;
        }

        // Resource identity banner spans the full content column above Resource nav + View.
        if let Some(header) = host.resource_header(tab, route)
            && let Some(open) = header.show(ui, |ui| {
                host.show_resource_header_actions(ui, window_id, pane, tab, route);
            })
            && host.apply_tab_open(ui, open)
        {
            return;
        }

        if host.tabs().active_id() != tab {
            return;
        }

        let workspace_bounds = ui.available_rect_before_wrap();
        if !workspace_bounds.is_positive() {
            return;
        }
        let mut workspace = ui.new_child(
            UiBuilder::new()
                .id_salt(("portal-resource-workspace", tab))
                .max_rect(workspace_bounds)
                .layout(Layout::top_down(Align::Min)),
        );
        workspace.shrink_clip_rect(workspace_bounds);

        if has_resource_nav
            && !resource_collapsed
            && let Some(open) = host.show_resource_nav(&mut workspace, window_id, pane, route)
            && host.apply_tab_open(&mut workspace, open)
        {
            return;
        }

        if host.tabs().active_id() != tab {
            return;
        }
        let margin = host.view_margin(route);
        let canvas = ShellThemeResource::active(&workspace)
            .palette
            .canvas_color();
        CentralPanel::default()
            .frame(Frame::new().fill(canvas).inner_margin(margin))
            .show(&mut workspace, |ui| {
                host.show_view(ui, window_id, pane, tab, route);
            });
    }
}

pub fn consume_exact_shortcut(input: &mut InputState, shortcut: &KeyboardShortcut) -> bool {
    let mut triggered = false;
    input.events.retain(|event| {
        if let Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat,
            ..
        } = event
            && *key == shortcut.logical_key
            && modifiers.matches_exact(shortcut.modifiers)
        {
            if !repeat {
                triggered = true;
            }
            return false;
        }
        true
    });
    triggered
}

fn paint_history_icon(painter: &Painter, rect: Rect, color: Color32) {
    PortalBrowserControl::History.paint(painter, rect.center(), Stroke::new(1.3, color));
}

fn show_main_nav_item<R: PortalRoute + Send + Sync>(
    ui: &mut Ui,
    item: &ShellNavItem<R>,
    expanded: bool,
    active_tab: PortalTabId,
    reorder_list: Option<Id>,
) -> (Option<ShellTabOpen<R>>, Option<(R, bool)>) {
    let (_, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 40.0),
        Sense::click_and_drag(),
    );
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Button,
            ui.is_enabled(),
            item.active,
            &item.label,
        )
    });
    let palette = ShellThemeResource::active(ui).palette;
    if item.active || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(
            response.rect,
            0.0,
            if item.active {
                palette.selected_color()
            } else {
                palette.hover_color()
            },
        );
    }
    let icon_rect = Rect::from_center_size(
        response.rect.left_center() + Vec2::new(22.0, 0.0),
        Vec2::splat(20.0),
    );
    let tint = if item.active {
        palette.text_color()
    } else {
        palette.muted_color()
    };
    item.icon.paint_at(ui, icon_rect, tint);
    if expanded {
        ui.painter().with_clip_rect(response.rect).text(
            response.rect.left_center() + Vec2::new(44.0, 0.0),
            Align2::LEFT_CENTER,
            &item.label,
            FontId::proportional(13.0),
            palette.text_color(),
        );
    }
    if item.active {
        ui.painter().rect_filled(
            Rect::from_min_size(response.rect.min, Vec2::new(3.0, response.rect.height())),
            0.0,
            palette.accent_color(),
        );
    }
    let mut moved = None;
    if let Some(list) = reorder_list
        && let Some(drag) = response.dnd_hover_payload::<ShellNavigationDrag<R>>()
        && drag.reorder_list == Some(list)
        && drag.target != item.route
        && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
    {
        let before = pointer.y < response.rect.center().y;
        ui.painter().hline(
            response.rect.x_range(),
            if before {
                response.rect.top()
            } else {
                response.rect.bottom()
            },
            Stroke::new(2.0, palette.accent_color()),
        );
        if response
            .dnd_release_payload::<ShellNavigationDrag<R>>()
            .is_some()
        {
            moved = Some((drag.target.clone(), before));
        }
    }
    let tooltip = item.tooltip.as_deref().unwrap_or(&item.label);
    let response = if DragAndDrop::has_any_payload(ui.ctx()) {
        response
    } else {
        response.tooltip_above(tooltip)
    };
    let open = ShellTabOpen::from_navigation_item(
        &response,
        || item.route.clone(),
        |drag| {
            drag.title = item.label.clone();
            drag.icon = item.icon.clone();
            drag.source_tab = Some(active_tab);
            drag.reorder_list = reorder_list;
        },
    );
    (open, moved)
}

fn tab_close_button(ui: &mut Ui, id: Id, title: &str, height: f32) -> bool {
    let (_, rect) = ui.allocate_space(Vec2::new(26.0, height));
    let label = format!("Close {title}");
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), &label));
    let visuals = ui.style().interact(&response);
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    }
    let center = rect.center();
    for direction in [-1.0, 1.0] {
        let arm = Vec2::new(3.5, direction * 3.5);
        ui.painter()
            .line_segment([center - arm, center + arm], visuals.fg_stroke);
    }
    let response = response.tooltip_above(label);
    response.clicked() || response.middle_clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_tabs::PortalTabs;
    use crate::shell_navigation_tile::navigation_tile;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use eframe::egui::vec2;
    use std::borrow::Cow;

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum MockRoute {
        Home,
        Create,
        List,
        Workspace,
        Detail { id: u32, section: &'static str },
    }

    impl PortalRoute for MockRoute {
        fn home() -> Self {
            Self::Home
        }
    }

    #[derive(Clone, Debug)]
    struct MockCustomNavDrag {
        route: MockRoute,
        title: String,
        source_window: PortalWindowId,
    }

    struct MockApp {
        tabs: PortalTabs<MockRoute>,
        cross_window_drag: Option<CrossWindowTabDrag>,
        status_note: String,
        retained_custom_drag: Option<MockCustomNavDrag>,
        custom_drag_clears: usize,
    }

    impl Default for MockApp {
        fn default() -> Self {
            Self {
                tabs: PortalTabs::default(),
                cross_window_drag: None,
                status_note: "Mock status ready".to_owned(),
                retained_custom_drag: None,
                custom_drag_clears: 0,
            }
        }
    }

    impl PortalShellHost<MockRoute> for MockApp {
        fn tabs(&self) -> &PortalTabs<MockRoute> {
            &self.tabs
        }

        fn tabs_mut(&mut self) -> &mut PortalTabs<MockRoute> {
            &mut self.tabs
        }

        fn cross_window_drag(&self) -> Option<&CrossWindowTabDrag> {
            self.cross_window_drag.as_ref()
        }

        fn cross_window_drag_mut(&mut self) -> &mut Option<CrossWindowTabDrag> {
            &mut self.cross_window_drag
        }

        fn middle_press_activates_pane(
            &self,
            _ui: &Ui,
            _pane: PortalPaneId,
            route: &MockRoute,
        ) -> bool {
            *route == MockRoute::Workspace
        }

        fn app_title(&self) -> &str {
            "Mock App"
        }

        fn route_title<'a>(
            &'a self,
            _tab: Option<PortalTabId>,
            route: &'a MockRoute,
        ) -> Cow<'a, str> {
            match route {
                MockRoute::Home => Cow::Borrowed("Home"),
                MockRoute::Create => Cow::Borrowed("Create Review"),
                MockRoute::List => Cow::Borrowed("Reviews"),
                MockRoute::Workspace => Cow::Borrowed("Workspace"),
                MockRoute::Detail { id, section } => Cow::Owned(format!("Review {id} · {section}")),
            }
        }

        fn route_icon(&self, _tab: Option<PortalTabId>, route: &MockRoute) -> ShellIcon {
            match route {
                MockRoute::Home => ShellIcon::Glyph("H"),
                MockRoute::Create => ShellIcon::Glyph("+"),
                MockRoute::List => ShellIcon::Glyph("R"),
                MockRoute::Workspace => ShellIcon::Glyph("W"),
                MockRoute::Detail { .. } => ShellIcon::Glyph("D"),
            }
        }

        fn route_hierarchy(&self, route: &MockRoute) -> Vec<MockRoute> {
            match route {
                MockRoute::Home => vec![MockRoute::Home],
                MockRoute::Create => vec![MockRoute::Home, MockRoute::Create],
                MockRoute::List => vec![MockRoute::Home, MockRoute::List],
                MockRoute::Workspace => vec![MockRoute::Home, MockRoute::Workspace],
                MockRoute::Detail { id, .. } => vec![
                    MockRoute::Home,
                    MockRoute::List,
                    MockRoute::Detail {
                        id: *id,
                        section: "Overview",
                    },
                    route.clone(),
                ],
            }
        }

        fn route_address(&self, route: &MockRoute) -> String {
            match route {
                MockRoute::Home => "mock home".to_owned(),
                MockRoute::Create => "mock create".to_owned(),
                MockRoute::List => "mock reviews".to_owned(),
                MockRoute::Workspace => "mock workspace".to_owned(),
                MockRoute::Detail { id, section } => {
                    format!("mock review {id} --section {section}")
                }
            }
        }

        fn resolve_omnibar(&mut self, query: &str) -> ShellOmnibarResolution<MockRoute> {
            match query.trim() {
                "mock home" | "home" => ShellOmnibarResolution::Navigate(MockRoute::Home),
                "mock create" | "create" => ShellOmnibarResolution::Navigate(MockRoute::Create),
                "mock reviews" | "reviews" => ShellOmnibarResolution::Navigate(MockRoute::List),
                "mock workspace" | "workspace" => {
                    ShellOmnibarResolution::Navigate(MockRoute::Workspace)
                }
                other => ShellOmnibarResolution::Error(format!("Unknown route: {other}")),
            }
        }

        fn main_nav_items(
            &self,
            _ui: &Ui,
            _window: PortalWindowId,
            _pane: PortalPaneId,
        ) -> Vec<ShellNavItem<MockRoute>> {
            let active = self.tabs.active();
            vec![
                ShellNavItem::new(
                    "home",
                    "Home",
                    ShellIcon::Glyph("H"),
                    MockRoute::Home,
                    *active == MockRoute::Home,
                ),
                ShellNavItem::new(
                    "create",
                    "Create Review",
                    ShellIcon::Glyph("+"),
                    MockRoute::Create,
                    *active == MockRoute::Create,
                ),
                ShellNavItem::new(
                    "reviews",
                    "Reviews",
                    ShellIcon::Glyph("R"),
                    MockRoute::List,
                    *active == MockRoute::List,
                ),
                ShellNavItem::new(
                    "workspace",
                    "Workspace",
                    ShellIcon::Glyph("W"),
                    MockRoute::Workspace,
                    *active == MockRoute::Workspace,
                ),
            ]
        }

        fn has_resource_nav(&self, route: &MockRoute) -> bool {
            matches!(route, MockRoute::Detail { .. })
        }

        fn resource_header(
            &self,
            _tab: PortalTabId,
            route: &MockRoute,
        ) -> Option<crate::shell_resource_header::ShellResourceHeader<MockRoute>> {
            let MockRoute::Detail { id, .. } = route else {
                return None;
            };
            Some(
                crate::shell_resource_header::ShellResourceHeader::new(
                    ShellIcon::Glyph("D"),
                    format!("Mock Resource {id}"),
                    "Review resource",
                )
                .with_parent("Reviews", MockRoute::List),
            )
        }

        fn show_resource_nav(
            &mut self,
            ui: &mut Ui,
            _window: PortalWindowId,
            pane: PortalPaneId,
            route: &MockRoute,
        ) -> Option<ShellTabOpen<MockRoute>> {
            let MockRoute::Detail { id, section } = route else {
                return None;
            };
            let mut sidebar = self.tabs.pane_resource_navigation(pane);
            let open = sidebar.show_resource(
                ui,
                "resource navigation",
                160.0,
                Frame::new().fill(UiThemeColors::central_panel_fill(ui.visuals())),
                |ui, show_labels| {
                    let mut chosen = None;
                    for candidate in ["Overview", "Files", "Checks"] {
                        if let Some(open) = navigation_tile(
                            ui,
                            candidate,
                            ShellIcon::Glyph("•"),
                            *section == candidate,
                            show_labels,
                            || MockRoute::Detail {
                                id: *id,
                                section: candidate,
                            },
                        ) {
                            chosen = Some(open);
                        }
                    }
                    chosen
                },
            );
            self.tabs.set_pane_resource_navigation(pane, sidebar);
            open
        }

        fn show_status_bar_items(
            &mut self,
            ui: &mut Ui,
            _window: PortalWindowId,
            _pane: Option<PortalPaneId>,
        ) {
            ui.label(&self.status_note);
        }

        fn show_view(
            &mut self,
            ui: &mut Ui,
            _window: PortalWindowId,
            _pane: PortalPaneId,
            _tab: PortalTabId,
            route: &MockRoute,
        ) {
            ui.heading(format!("View: {}", self.route_title(None, route)));
        }

        fn active_custom_navigation_drag(
            &mut self,
            ctx: &Context,
        ) -> Option<ShellCustomNavigationDrag> {
            let drag = DragAndDrop::payload::<MockCustomNavDrag>(ctx)?;
            self.retained_custom_drag = Some((*drag).clone());
            Some(ShellCustomNavigationDrag {
                source_window: drag.source_window,
                title: drag.title.clone(),
                icon: self.route_icon(None, &drag.route),
            })
        }

        fn complete_custom_navigation_drag(
            &mut self,
            ctx: &Context,
            target: Option<crate::cross_window_drop_target::CrossWindowDropTarget>,
            position: Option<Pos2>,
            size: Vec2,
        ) -> bool {
            let drag = DragAndDrop::take_payload::<MockCustomNavDrag>(ctx)
                .map(|payload| (*payload).clone())
                .or_else(|| self.retained_custom_drag.take());
            self.retained_custom_drag = None;
            let Some(drag) = drag else {
                return false;
            };
            if let Some(drop_target) = target {
                if drop_target.join {
                    self.tabs.open_in_pane(drag.route, drop_target.pane);
                } else {
                    self.tabs
                        .open_in_split(drag.route, drop_target.pane, drop_target.side);
                }
            } else {
                self.tabs.open_in_new_window(drag.route, position, size);
            }
            true
        }

        fn clear_custom_navigation_drag(&mut self, _ctx: &Context) {
            if self.retained_custom_drag.take().is_some() {
                self.custom_drag_clears += 1;
            }
        }
    }

    fn rendered_texts(output: &eframe::egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn middle_button_selects_only_an_opted_in_surface_before_its_view_draws() {
        use eframe::egui::Event;
        use eframe::egui::Modifiers;

        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1100., 720.));
        let mut app = MockApp::default();
        app.tabs.open(MockRoute::List);
        let list_tab = app.tabs.active_id();
        let list_pane = app.tabs.active_pane();
        let editor =
            app.tabs
                .open_in_split(MockRoute::Workspace, list_pane, PortalSplitSide::Right);
        let workspace = app.tabs.active_pane();
        let window = PortalWindowId::ROOT;
        let paint = |app: &mut MockApp, pane, events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    PortalShell::show_workspace_pane(app, ui, window, pane, screen);
                },
            );
            output.textures_delta.clear();
            assert_eq!(
                app.tabs.active_id(),
                app.tabs.window(window).unwrap().active
            );
        };
        let pos = screen.center();
        let pointer = |pressed| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Middle,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        paint(&mut app, list_pane, vec![]);
        paint(&mut app, list_pane, pointer(true));
        assert_eq!(app.tabs.active_id(), editor);
        paint(&mut app, list_pane, pointer(false));
        app.tabs.select(app.tabs.index_of(list_tab).unwrap());
        paint(&mut app, workspace, vec![]);
        paint(&mut app, workspace, pointer(true));
        assert_eq!(app.tabs.active_id(), editor);
        paint(&mut app, workspace, pointer(false));
        assert_eq!(app.tabs.active_id(), editor);
    }

    #[test]
    fn four_route_mock_shell_renders_all_seven_regions_navigates_and_splits() {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 760.0));
        let mut app = MockApp::default();

        // Navigate Home -> Reviews -> Detail(1, "Files") so History, Hierarchy, Resource nav,
        // Omnibar, Tabs, Main nav, and Status bar are all populated.
        app.tabs.open(MockRoute::List);
        app.tabs.open(MockRoute::Detail {
            id: 1,
            section: "Files",
        });
        let left_pane = app.tabs.active_pane();
        let workspace_tab =
            app.tabs
                .open_in_split(MockRoute::Workspace, left_pane, PortalSplitSide::Right);
        assert!(app.tabs.is_split());
        assert_eq!(app.tabs.active_id(), workspace_tab);

        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                PortalShell::draw(&mut app, ui);
            },
        );
        output.textures_delta.clear();
        let texts = rendered_texts(&output);

        // Verify Resource Header renders ABOVE Resource Nav (Azure Portal spatial grammar).
        let text_y = |needle: &str| -> Option<f32> {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == needle => {
                    Some(text.visual_bounding_rect().top())
                }
                _ => None,
            })
        };
        if let (Some(header_y), Some(nav_y)) = (text_y("Mock Resource 1"), text_y("Checks")) {
            assert!(
                header_y < nav_y,
                "Resource Header ({header_y}) must sit above Resource Nav ({nav_y})"
            );
        } else {
            panic!("Missing Resource Header or Resource Nav text in {texts:?}");
        }

        // Verify all 7 shell regions + split pane content rendered cleanly:
        assert!(
            texts.iter().any(|t| t.contains("mock workspace")),
            "Omnibar address missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "New tab" || t == "+"),
            "Tabs rail missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("View: Workspace")),
            "Right split View missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("View: Review 1 · Files")),
            "Left split View missing: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t == "Overview" || t == "Files" || t == "Checks"),
            "Resource nav / Hierarchy breadcrumbs missing: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Mock status ready"),
            "Status bar missing: {texts:?}"
        );

        // Verify Omnibar resolution routes cleanly and errors gracefully on invalid input.
        assert_eq!(
            app.resolve_omnibar("create"),
            ShellOmnibarResolution::Navigate(MockRoute::Create)
        );
        assert!(matches!(
            app.resolve_omnibar("nonexistent"),
            ShellOmnibarResolution::Error(_)
        ));
    }

    #[test]
    fn f10_toggles_only_the_focused_splits_navigation_bars() {
        for per_pane in [true, false] {
            let ctx = Context::default();
            let mut app = MockApp::default();
            app.tabs.navigation.toolbar_per_pane = per_pane;
            app.tabs.open(MockRoute::List);
            let left = app.tabs.active_pane();
            let left_tab = app.tabs.active_id();
            let workspace =
                app.tabs
                    .open_in_split(MockRoute::Workspace, left, PortalSplitSide::Right);
            let right = app.tabs.active_pane();
            let draw = |app: &mut MockApp, modifiers: Option<Modifiers>| {
                let events = modifiers
                    .into_iter()
                    .flat_map(|modifiers| {
                        [true, false].map(|pressed| Event::Key {
                            key: Key::F10,
                            physical_key: Some(Key::F10),
                            pressed,
                            repeat: false,
                            modifiers,
                        })
                    })
                    .collect();
                let mut output = ctx.run_ui(
                    RawInput {
                        focused: true,
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1800., 800.))),
                        events,
                        ..Default::default()
                    },
                    |ui| PortalShell::draw(app, ui),
                );
                output.textures_delta.clear();
                rendered_texts(&output)
            };
            draw(&mut app, None);
            let shown = draw(&mut app, Some(Modifiers::SHIFT));
            assert!(shown.iter().any(|s| s == "mock workspace"));
            let hidden = draw(&mut app, Some(Modifiers::NONE));
            assert!(app.tabs.navigation_bars_hidden(right));
            assert!(!app.tabs.navigation_bars_hidden(left));
            assert!(!hidden.iter().any(|s| s == "mock workspace"));
            assert!(hidden.iter().any(|s| s.contains("View: Workspace")));
            assert!(
                hidden.iter().filter(|s| *s == "Workspace").count()
                    < shown.iter().filter(|s| *s == "Workspace").count()
            );
            app.tabs.select(app.tabs.index_of(left_tab).unwrap());
            assert!(draw(&mut app, None).iter().any(|s| s == "mock reviews"));
            app.tabs.select(app.tabs.index_of(workspace).unwrap());
            assert!(
                draw(&mut app, Some(Modifiers::NONE))
                    .iter()
                    .any(|s| s == "mock workspace")
            );
            assert!(!app.tabs.navigation_bars_hidden(right));
        }
    }

    #[test]
    fn sidebar_shortcuts_toggle_tabs_and_resource_nav_horizontal_and_vertical() {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 760.0));
        let mut app = MockApp::default();
        app.tabs.open(MockRoute::Detail {
            id: 7,
            section: "Files",
        });
        let pane = app.tabs.active_pane();
        let press = |app: &mut MockApp, key: Key, modifiers: Modifiers| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events: vec![
                        Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed: true,
                            repeat: false,
                            modifiers,
                        },
                        Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed: false,
                            repeat: false,
                            modifiers,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    PortalShell::draw(app, ui);
                },
            );
            output.textures_delta.clear();
        };

        let initial_tabs = app.tabs.pane_tabs_rail(pane);
        let initial_resource = app.tabs.pane_resource_navigation(pane);
        assert_eq!(initial_tabs, SidebarState::expanded());
        assert_eq!(initial_resource, SidebarState::expanded());

        // Ctrl+B toggles Tabs horizontal collapse only.
        press(&mut app, Key::B, Modifiers::CTRL);
        assert_eq!(
            app.tabs.pane_tabs_rail(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: false,
            }
        );
        assert_eq!(app.tabs.pane_resource_navigation(pane), initial_resource);

        // Ctrl+Shift+B toggles Tabs vertical collapse without losing horizontal state.
        press(&mut app, Key::B, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(
            app.tabs.pane_tabs_rail(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: true,
            }
        );
        assert_eq!(app.tabs.pane_resource_navigation(pane), initial_resource);

        // Ctrl+H toggles Resource nav horizontal collapse only.
        press(&mut app, Key::H, Modifiers::CTRL);
        assert_eq!(
            app.tabs.pane_resource_navigation(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: false,
            }
        );
        assert_eq!(
            app.tabs.pane_tabs_rail(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: true,
            }
        );

        // Ctrl+Shift+H toggles Resource nav vertical collapse without losing horizontal state.
        press(&mut app, Key::H, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(
            app.tabs.pane_resource_navigation(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: true,
            }
        );

        // Ctrl+Alt+B / Ctrl+Alt+H do not misfire into sidebar shortcuts.
        press(&mut app, Key::B, Modifiers::CTRL | Modifiers::ALT);
        press(&mut app, Key::H, Modifiers::CTRL | Modifiers::ALT);
        assert_eq!(
            app.tabs.pane_tabs_rail(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: true,
            }
        );
        assert_eq!(
            app.tabs.pane_resource_navigation(pane),
            SidebarState {
                expanded: false,
                collapsed_vertically: true,
            }
        );

        // Pressing the same shortcuts again restores both rails cleanly.
        press(&mut app, Key::B, Modifiers::CTRL | Modifiers::SHIFT);
        press(&mut app, Key::B, Modifiers::CTRL);
        press(&mut app, Key::H, Modifiers::CTRL | Modifiers::SHIFT);
        press(&mut app, Key::H, Modifiers::CTRL);
        assert_eq!(app.tabs.pane_tabs_rail(pane), SidebarState::expanded());
        assert_eq!(
            app.tabs.pane_resource_navigation(pane),
            SidebarState::expanded()
        );
    }

    #[test]
    fn vertically_collapsed_resource_nav_leaves_no_left_side_strip() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 640.0));
        let mut app = MockApp::default();
        app.tabs.open(MockRoute::Detail {
            id: 9,
            section: "Files",
        });
        let pane = app.tabs.active_pane();
        app.tabs
            .set_pane_tabs_rail(pane, SidebarState::expanded().collapsed_vertically());
        PortalShell::set_main_nav_state(
            &mut app,
            pane,
            SidebarState::expanded().collapsed_vertically(),
        );
        app.tabs
            .set_pane_resource_navigation(pane, SidebarState::expanded().collapsed_vertically());

        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                PortalShell::draw(&mut app, ui);
            },
        );
        output.textures_delta.clear();

        // All three vertical-expand controls sit together in the top-left breadcrumb row.
        let tree = output.platform_output.accesskit_update.unwrap();
        for expected in [
            "Show browser tabs",
            "Show main navigation",
            "Show section navigation",
        ] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(expected)),
                "Missing top-row vertical expand control {expected:?}"
            );
        }

        // The view heading must align cleanly at the view margin (no leftover 28px side strip).
        let view_left = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "View: Review 9 · Files" => {
                    Some(text.visual_bounding_rect().left())
                }
                _ => None,
            })
            .expect("View heading should render");
        assert!(
            view_left < 24.0,
            "Collapsed resource nav must not reserve a 28px side strip; view started at x={view_left}"
        );
    }

    #[test]
    fn custom_navigation_drag_tears_off_and_drops_across_windows() {
        let ctx = Context::default();
        let mut init = ctx.run_ui(RawInput::default(), |_| {});
        init.textures_delta.clear();
        let mut app = MockApp::default();

        // Configure synthetic OS window bounds for the root window.
        let root_rect = Rect::from_min_size(Pos2::new(100.0, 100.0), vec2(800.0, 600.0));
        {
            let root = app.tabs.window_mut(PortalWindowId::ROOT).unwrap();
            root.inner_rect = Some(root_rect);
            root.outer_rect = Some(root_rect.expand(8.0));
            root.pixels_per_point = 1.0;
            let local = Rect::from_min_size(Pos2::ZERO, root_rect.size());
            root.pane_geometries.push(PortalWindowPaneGeometry {
                pane: root.layout.first_pane(),
                bounds: local,
                content: local,
            });
        }

        // 1. Drag a custom navigation item outside the root window -> tears off into a new window.
        DragAndDrop::set_payload(
            &ctx,
            MockCustomNavDrag {
                route: MockRoute::List,
                title: "Reviews".to_owned(),
                source_window: PortalWindowId::ROOT,
            },
        );
        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            true,
            Some(Pos2::new(1400.0, 320.0)),
        );
        let drag_state = app
            .cross_window_drag
            .as_ref()
            .expect("custom nav drag should populate cross_window_drag");
        assert!(drag_state.outside_all_windows);
        assert!(drag_state.left_source_window);

        // Simulate egui clearing DragAndDrop before the release pass completes: retained payload still completes tear-off.
        let _ = DragAndDrop::take_payload::<MockCustomNavDrag>(&ctx);
        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            false,
            Some(Pos2::new(1400.0, 320.0)),
        );
        assert!(app.cross_window_drag.is_none());
        let secondary_ids = app.tabs.secondary_window_ids();
        assert_eq!(secondary_ids.len(), 1);
        let secondary_id = secondary_ids[0];
        let secondary_tab = app.tabs.window(secondary_id).unwrap().active;
        assert_eq!(
            app.tabs.tab(secondary_tab).unwrap().target(),
            &MockRoute::List
        );

        // Give the new secondary window concrete screen bounds for cross-window drop tests.
        let sec_rect = Rect::from_min_size(Pos2::new(1200.0, 100.0), vec2(800.0, 600.0));
        let sec_pane = app.tabs.window(secondary_id).unwrap().layout.first_pane();
        {
            let sec = app.tabs.window_mut(secondary_id).unwrap();
            sec.inner_rect = Some(sec_rect);
            sec.outer_rect = Some(sec_rect.expand(8.0));
            sec.pixels_per_point = 1.0;
            let local = Rect::from_min_size(Pos2::ZERO, sec_rect.size());
            sec.pane_geometries.push(PortalWindowPaneGeometry {
                pane: sec_pane,
                bounds: local,
                content: local,
            });
        }

        // 2. Drag another custom navigation item from root over the secondary window's center -> joins that pane.
        DragAndDrop::set_payload(
            &ctx,
            MockCustomNavDrag {
                route: MockRoute::Workspace,
                title: "Workspace".to_owned(),
                source_window: PortalWindowId::ROOT,
            },
        );
        let sec_center = sec_rect.center();
        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            true,
            Some(sec_center),
        );
        let hover = app
            .cross_window_drag
            .as_ref()
            .and_then(|drag| drag.hovered_target)
            .expect("hovering secondary center should resolve drop target");
        assert_eq!(hover.window, secondary_id);
        assert!(hover.join);

        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            false,
            Some(sec_center),
        );
        assert_eq!(app.tabs.secondary_window_ids().len(), 1);
        let sec_tabs = app.tabs.tabs_in_window(secondary_id);
        assert_eq!(sec_tabs.len(), 2);
        assert!(
            sec_tabs
                .iter()
                .any(|id| app.tabs.tab(*id).unwrap().target() == &MockRoute::Workspace)
        );

        // 3. Drag over the secondary window's right edge -> splits that secondary window.
        DragAndDrop::set_payload(
            &ctx,
            MockCustomNavDrag {
                route: MockRoute::Create,
                title: "Create Review".to_owned(),
                source_window: PortalWindowId::ROOT,
            },
        );
        let sec_right = Pos2::new(sec_rect.right() - 20.0, sec_rect.center().y);
        PortalShell::update_cross_window_tab_drag_with_input(&mut app, &ctx, true, Some(sec_right));
        let split_hover = app
            .cross_window_drag
            .as_ref()
            .and_then(|drag| drag.hovered_target)
            .expect("hovering secondary right edge should resolve split target");
        assert_eq!(split_hover.window, secondary_id);
        assert!(!split_hover.join);
        assert_eq!(split_hover.side, PortalSplitSide::Right);

        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            false,
            Some(sec_right),
        );
        assert!(matches!(
            app.tabs.window_layout(secondary_id),
            PortalPaneLayout::Split { .. }
        ));

        // 4. Drag outside then return inside root window and release -> cancels cleanly without opening a window.
        let before_windows = app.tabs.windows().len();
        DragAndDrop::set_payload(
            &ctx,
            MockCustomNavDrag {
                route: MockRoute::Home,
                title: "Home".to_owned(),
                source_window: PortalWindowId::ROOT,
            },
        );
        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            true,
            Some(Pos2::new(2500.0, 200.0)),
        );
        PortalShell::update_cross_window_tab_drag_with_input(
            &mut app,
            &ctx,
            false,
            Some(root_rect.center()),
        );
        assert_eq!(app.tabs.windows().len(), before_windows);
        assert!(app.retained_custom_drag.is_none());
        assert!(app.custom_drag_clears >= 1);
    }

    #[test]
    fn collapse_all_and_expand_all_buttons_toggle_all_nav_rails_in_one_click() {
        use eframe::egui::accesskit::Action;
        use eframe::egui::accesskit::ActionRequest;
        use eframe::egui::accesskit::TreeId;

        let ctx = Context::default();
        ctx.enable_accesskit();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(960.0, 640.0));
        let mut app = MockApp::default();
        app.tabs.open(MockRoute::Detail {
            id: 7,
            section: "Overview",
        });
        let pane = app.tabs.active_pane();
        // Mix horizontal states to ensure vertical Collapse All / Expand All preserve them.
        app.tabs
            .set_pane_tabs_rail(pane, SidebarState::icons_only());
        PortalShell::set_main_nav_state(&mut app, pane, SidebarState::expanded());
        app.tabs
            .set_pane_resource_navigation(pane, SidebarState::icons_only());

        let draw = |app: &mut MockApp, events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    PortalShell::draw(app, ui);
                },
            );
            output.textures_delta.clear();
            output
        };

        // 1. All 3 rails visible -> wide Collapse All button appears beneath the individual collapse buttons.
        let frame = draw(&mut app, Vec::new());
        let tree = frame.platform_output.accesskit_update.unwrap();
        let (collapse_all_id, collapse_all_node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Collapse all navigation rails vertically"))
            .expect("Collapse All button should be visible when multiple rails are expanded");
        let (_, tabs_collapse_node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Collapse browser tabs vertically"))
            .expect("individual tabs collapse toggle should be visible");
        let (_, resource_collapse_node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Collapse resource navigation vertically"))
            .expect("individual resource collapse toggle should be visible");
        let all_bounds = collapse_all_node.bounds().expect("collapse-all bounds");
        let tabs_bounds = tabs_collapse_node.bounds().expect("tabs collapse bounds");
        let res_bounds = resource_collapse_node
            .bounds()
            .expect("resource collapse bounds");
        assert!(
            all_bounds.y0 >= tabs_bounds.y1 - 1.0,
            "Collapse All should rest beneath the individual vertical collapse toggles: all={all_bounds:?}, tabs={tabs_bounds:?}"
        );
        assert!(
            all_bounds.x1 - all_bounds.x0 >= (res_bounds.x1 - tabs_bounds.x0) - 4.0,
            "Collapse All should span across all visible navigation rails: all={all_bounds:?}, tabs={tabs_bounds:?}, res={res_bounds:?}"
        );

        // 2. One click collapses all 3 rails vertically while preserving each rail's horizontal choice.
        draw(
            &mut app,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *collapse_all_id,
                data: None,
            })],
        );
        assert_eq!(
            app.tabs.pane_tabs_rail(pane),
            SidebarState::icons_only().collapsed_vertically()
        );
        assert_eq!(
            PortalShell::main_nav_state(&app, pane),
            SidebarState::expanded().collapsed_vertically()
        );
        assert_eq!(
            app.tabs.pane_resource_navigation(pane),
            SidebarState::icons_only().collapsed_vertically()
        );

        // 3. All 3 rails collapsed -> Collapse All disappears and wide Expand All sits above the 3 Show buttons.
        let collapsed_frame = draw(&mut app, Vec::new());
        let tree = collapsed_frame.platform_output.accesskit_update.unwrap();
        assert!(
            !tree
                .nodes
                .iter()
                .any(|(_, node)| node.label() == Some("Collapse all navigation rails vertically")),
            "Collapse All must hide when no rails are expanded"
        );
        let (expand_all_id, expand_all_node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Expand all navigation rails"))
            .expect("Expand All button should be visible at top when multiple rails are collapsed");
        let (_, show_tabs_node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Show browser tabs"))
            .expect("Show browser tabs button should be visible");
        let (_, show_resource_node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Show section navigation"))
            .expect("Show section navigation button should be visible");
        let exp_all_bounds = expand_all_node.bounds().expect("expand-all bounds");
        let show_tabs_bounds = show_tabs_node.bounds().expect("show tabs bounds");
        let show_res_bounds = show_resource_node.bounds().expect("show resource bounds");
        assert!(
            exp_all_bounds.y1 <= show_tabs_bounds.y0 + 1.0,
            "Expand All should sit above the individual expand buttons: all={exp_all_bounds:?}, tabs={show_tabs_bounds:?}"
        );
        assert!(
            exp_all_bounds.x1 - exp_all_bounds.x0
                >= (show_res_bounds.x1 - show_tabs_bounds.x0) - 2.0,
            "Expand All should span across the collapsed rail expand buttons: all={exp_all_bounds:?}"
        );

        // 4. One click expands all 3 rails back while preserving horizontal states.
        draw(
            &mut app,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *expand_all_id,
                data: None,
            })],
        );
        assert_eq!(app.tabs.pane_tabs_rail(pane), SidebarState::icons_only());
        assert_eq!(
            PortalShell::main_nav_state(&app, pane),
            SidebarState::expanded()
        );
        assert_eq!(
            app.tabs.pane_resource_navigation(pane),
            SidebarState::icons_only()
        );
    }
}
