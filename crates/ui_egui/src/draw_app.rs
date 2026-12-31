use crate::agent_chat::show_agent_chat;
use crate::app::MyApp;
use crate::azure_tags_inventory_ui::azure_tags_inventory_ui;
use crate::cross_window_tab_drag::CrossWindowTabDrag;
use crate::diagnostic_page::DiagnosticPage;
use crate::entra_directory_ui::show_entra_directory;
use crate::file_drag_and_drop::ui_file_drag_and_drop;
use crate::icons::portal_target_icon_in;
use crate::navigation_disposition::NavigationDisposition;
use crate::notebook_ui::show_notebook;
use crate::notebook_ui::show_notebooks_section;
use crate::portal_about::show_portal_about;
use crate::portal_auditing::show_portal_auditing;
use crate::portal_azure_devops_organization::show_azure_devops_organization;
use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_azure_devops_pipeline::show_azure_devops_pipeline;
use crate::portal_azure_devops_pipeline_run::show_azure_devops_pipeline_run;
use crate::portal_azure_devops_project::show_azure_devops_project;
use crate::portal_azure_devops_work_item::show_azure_devops_work_item;
use crate::portal_helix_server_ui::show_helix_server;
use crate::portal_helix_servers_ui::show_helix_servers;
use crate::portal_home::portal_home;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_pim::show_portal_pim;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_action::PortalTabAction;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use crate::portal_theme_ui::show_portal_theme_resource;
use crate::portal_window_id::PortalWindowId;
use crate::portal_workspace::navigation_drop;
use crate::registry_view::RegistryView;
use crate::resource_output_ui::resource_output_ui;
use crate::scope_detail::scope_detail_ui;
use crate::scope_tags_browser::refresh_tagged_inventories;
use crate::shell_command_details::ShellCommandDetails;
use crate::shell_navigation::show_shell_navigation;
use crate::sidebar_expansion_toggle::show_vertical_expand_controls;
use crate::sidebar_state::SidebarState;
use crate::storage_explorer_ui::storage_container_ui;
use crate::windows::azure_devops_organizations_window::azure_devops_organizations_ui;
use crate::windows::dir_window::local_path_ui;
use crate::windows::management_groups_window::management_groups_ui;
use crate::windows::resource_groups_window::resource_groups_ui;
use crate::windows::resources_window::resources_of_type_ui;
use crate::windows::resources_window::resources_ui;
use crate::windows::selected_items_window::selected_items_ui;
use crate::windows::starting_points_window::starting_points_ui;
use crate::windows::work_dirs_window::DNDResponse;
use crate::windows::work_dirs_window::work_dirs_ui;
use cloud_terrastodon_shell::PortalTabUiState;
use cloud_terrastodon_ui_shell::cross_window_drop_target::CrossWindowDropTarget;
use cloud_terrastodon_ui_shell::portal_shell::PortalShell;
use cloud_terrastodon_ui_shell::portal_shell_host::PortalShellHost;
use cloud_terrastodon_ui_shell::shell_custom_navigation_drag::ShellCustomNavigationDrag;
use cloud_terrastodon_ui_shell::shell_icon::ShellIcon;
use eframe::egui::Area;
use eframe::egui::CentralPanel;
use eframe::egui::Context;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Margin;
use eframe::egui::Order;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Instant;

const CT_CROSS_WINDOW_NAV_DRAG_KEY: &str = "ct_cross_window_portal_nav_drag";

fn remember_portal_navigation_drag(
    ctx: &Context,
    tabs: &PortalTabs,
) -> Option<ShellCustomNavigationDrag> {
    let drag = DragAndDrop::payload::<PortalNavigationDrag>(ctx)?;
    let source_window = drag
        .source_tab
        .and_then(|id| tabs.tab_window(id))
        .unwrap_or_else(|| tabs.active_window());
    ctx.data_mut(|data| {
        data.insert_temp(Id::new(CT_CROSS_WINDOW_NAV_DRAG_KEY), Arc::clone(&drag));
    });
    Some(ShellCustomNavigationDrag {
        source_window,
        title: drag.title.clone(),
        icon: ShellIcon::from_image(drag.icon.clone()),
    })
}

fn take_portal_navigation_drag(ctx: &Context) -> Option<Arc<PortalNavigationDrag>> {
    let storage_id = Id::new(CT_CROSS_WINDOW_NAV_DRAG_KEY);
    let active = DragAndDrop::take_payload::<PortalNavigationDrag>(ctx);
    let retained = ctx.data_mut(|data| {
        let saved = data.get_temp::<Arc<PortalNavigationDrag>>(storage_id);
        data.remove::<Arc<PortalNavigationDrag>>(storage_id);
        saved
    });
    active.or(retained)
}

fn clear_portal_navigation_drag(ctx: &Context) {
    ctx.data_mut(|data| {
        data.remove::<Arc<PortalNavigationDrag>>(Id::new(CT_CROSS_WINDOW_NAV_DRAG_KEY));
    });
}

impl PortalShellHost<PortalTabTarget, PortalTabUiState> for MyApp {
    fn tabs(&self) -> &PortalTabs {
        &self.tabs
    }

    fn tabs_mut(&mut self) -> &mut PortalTabs {
        &mut self.tabs
    }

    fn cross_window_drag(&self) -> Option<&CrossWindowTabDrag> {
        self.cross_window_drag.as_ref()
    }

    fn cross_window_drag_mut(&mut self) -> &mut Option<CrossWindowTabDrag> {
        &mut self.cross_window_drag
    }

    fn app_title(&self) -> &str {
        "Cloud Terrastodon"
    }

    fn route_title<'a>(
        &'a self,
        tab: Option<PortalTabId>,
        route: &'a PortalTabTarget,
    ) -> Cow<'a, str> {
        self.tab_rail_title_for(tab, route)
    }

    fn route_icon(&self, tab: Option<PortalTabId>, route: &PortalTabTarget) -> ShellIcon {
        ShellIcon::from_image(portal_target_icon_in(
            tab.and_then(|id| self.azure_content_for_tab(id)),
            route,
        ))
    }

    fn can_refresh(&self, tab: PortalTabId, route: &PortalTabTarget) -> bool {
        self.azure_content_for_tab(tab)
            .is_some_and(|content| self.can_refresh_portal_view_in(route, tab, content))
    }

    fn root_main_navigation(&self) -> SidebarState {
        self.navigation
    }

    fn set_root_main_navigation(&mut self, state: SidebarState) {
        self.navigation = state;
    }

    fn themes_route(&self) -> Option<PortalTabTarget> {
        Some(PortalTabTarget::Page(PortalPage::Theme))
    }

    fn shortcuts_enabled(&self) -> bool {
        self.work_item_leave.is_none()
            && !self
                .favorites
                .dialogs
                .contains_key(&self.tabs.active_window())
            && !self
                .favorites
                .navigation
                .contains_key(&self.tabs.active_id())
    }

    fn handle_application_shortcuts(&mut self, ui: &Ui) {
        self.favorite_shortcuts(ui);
        self.favorite_manager_shortcuts(ui);
    }

    fn vertical_tabs_shortcut(&self) -> KeyboardShortcut {
        crate::favorites_bar::vertical_tabs_shortcut()
    }

    fn show_tab_context_actions(&self, ui: &mut Ui, tab: PortalTabId, route: &PortalTabTarget) {
        if route.can_favorite() {
            ui.separator();
            if ui
                .add_enabled(
                    self.favorites.can_edit(),
                    eframe::egui::Button::new("Add to favorites"),
                )
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(Id::new("favorite-tab"), tab));
                ui.close();
            }
        }
    }

    fn show_window_overlays(&mut self, ui: &mut Ui, window: PortalWindowId) {
        self.handle_link_favorite(ui);
        self.show_pending_navigation(ui);
        self.show_favorites_dialog(ui, window);
    }

    fn middle_press_activates_pane(
        &self,
        ui: &Ui,
        pane: PortalPaneId,
        route: &PortalTabTarget,
    ) -> bool {
        self.canvases.pan_target(ui, pane, route)
    }

    fn on_frame_begin(&mut self, ui: &mut Ui) {
        self.poll_favorites(ui);
        self.poll_agent_chat(ui.ctx());
        crate::canvas::poll(self, ui.ctx());
        crate::notebook_ui::poll_notebook_runs(self, ui.ctx());
        self.activity_now = Instant::now();
        self.prepare_activity_frame(self.activity_now);
    }

    fn on_root_window_after(&mut self, ctx: &Context) {
        ui_file_drag_and_drop(self, ctx);
    }

    fn on_frame_end(&mut self, ctx: &Context) {
        self.canvases.finish_frame(ctx);
        self.agent_chat.retain_visible_editors(&self.tabs);
        self.operation_pages.retain(|tab, page| {
            self.tabs
                .tab(*tab)
                .is_some_and(|t| t.meta.generation == page.generation)
        });
        self.finish_activity_frame(ctx, self.activity_now);
        DiagnosticPage::apply_pending(self, ctx);
    }

    fn on_active_context_changed(&mut self) {
        self.sync_azure_content();
    }

    fn on_before_render_tab(&mut self, pane: PortalPaneId, _tab: PortalTabId) {
        self.sync_azure_content();
        self.azure
            .resource_inventories
            .retain(|&candidate, _| candidate == pane);
        refresh_tagged_inventories(self);
    }

    fn on_after_render_tab(&mut self, _pane: PortalPaneId, _tab: PortalTabId) {
        self.sync_azure_content();
    }

    fn close_secondary_window(&mut self, window: PortalWindowId) {
        self.close_secondary_window(window);
    }

    fn apply_tab_action(&mut self, ui: &mut Ui, action: PortalTabAction) {
        self.apply_portal_tab_action(ui, action);
    }

    fn handle_history_input(&mut self, ui: &Ui) {
        self.handle_history_input(ui);
    }

    fn handle_pane_history_buttons(&mut self, ui: &Ui, tab: PortalTabId) {
        self.handle_pane_history_buttons(ui, tab);
    }

    fn show_omnibar(&mut self, ui: &mut Ui, _window: PortalWindowId, focused: bool) -> Rect {
        self.portal_browser_toolbar(ui, focused)
    }

    fn show_main_nav(&mut self, ui: &mut Ui, _window: PortalWindowId, _pane: PortalPaneId) {
        self.portal_navigation(ui);
    }

    fn show_status_bar(
        &mut self,
        ui: &mut Ui,
        _window: PortalWindowId,
        _pane: Option<PortalPaneId>,
    ) {
        self.show_status_bar(ui, self.activity_now);
    }

    fn show_floating_status(&mut self, ui: &mut Ui) {
        self.show_floating_toasts(ui, self.activity_now);
    }

    fn view_margin(&self, route: &PortalTabTarget) -> Margin {
        target_body_margin(route)
    }

    fn has_resource_nav(&self, route: &PortalTabTarget) -> bool {
        target_has_resource_navigation(route)
    }

    fn show_pane_content(
        &mut self,
        ui: &mut Ui,
        _window: PortalWindowId,
        _pane: PortalPaneId,
        _tab: PortalTabId,
        route: &PortalTabTarget,
    ) {
        // Never wrap the whole pane in an outer margin: breadcrumbs and Resource
        // navigation sidebars must always sit flush against the pane boundary.
        // Flat views without Resource navigation receive padding inside `show_portal_tab`.
        self.show_portal_tab(ui, route.clone());
        DiagnosticPage::apply_pending(self, ui.ctx());
    }

    fn show_view(
        &mut self,
        ui: &mut Ui,
        _window: PortalWindowId,
        _pane: PortalPaneId,
        _tab: PortalTabId,
        route: &PortalTabTarget,
    ) {
        self.show_portal_tab(ui, route.clone());
        DiagnosticPage::apply_pending(self, ui.ctx());
    }

    fn show_background_context_menu(&mut self, ui: &mut Ui, window_id: PortalWindowId) {
        if let Some(open) = crate::portal_theme_ui::show_appearance_menu_links(
            ui,
            window_id,
            Some(self.tabs.active_id()),
            false,
        ) {
            open.apply(self);
        }
    }

    fn show_extra_drag_preview(&self, ui: &mut Ui, pointer: Pos2) {
        if let Some(drag) = DragAndDrop::payload::<PortalNavigationDrag>(ui.ctx()) {
            Area::new(Id::new("portal-nav-drag-preview"))
                .order(Order::Tooltip)
                .current_pos(pointer + Vec2::new(12.0, 10.0))
                .interactable(false)
                .fade_in(false)
                .show(ui, |ui| {
                    Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(
                                Image::new(drag.icon.clone()).fit_to_exact_size(Vec2::splat(16.0)),
                            );
                            ui.label(&drag.title);
                            if let Some(cross) = &self.cross_window_drag {
                                if let Some(target) = cross.hovered_target {
                                    ui.weak(format!("→ {}", target.window.label()));
                                } else if cross.outside_all_windows {
                                    ui.weak("→ New window");
                                }
                            }
                        });
                    });
                });
        }
    }

    fn handle_custom_workspace_drop(
        &mut self,
        ui: &Ui,
        destination: PortalPaneId,
        bounds: Rect,
        content: Rect,
        pointer: Pos2,
    ) -> bool {
        if crate::canvas::tab_drop(self, ui, destination, pointer) {
            return true;
        }
        let Some((drag, split)) =
            navigation_drop(ui, bounds, content, pointer, self.tabs.is_split())
        else {
            return false;
        };
        if drag.drop_favorite(self, NavigationDisposition::Pane(destination, split)) {
            ui.ctx().request_repaint();
            return true;
        }
        let Some(open) = drag.open() else {
            return false;
        };
        let target = open.target().clone();
        let configure = |app: &mut MyApp, tab| drag.seed_tab(app, tab);
        if let Some(side) = split {
            self.open_split_tab_with(target, destination, side, drag.source_tab, configure);
        } else {
            self.open_pane_tab_with(target, destination, drag.source_tab, configure);
        }
        ui.ctx().request_repaint();
        true
    }

    fn active_custom_navigation_drag(
        &mut self,
        ctx: &Context,
    ) -> Option<ShellCustomNavigationDrag> {
        remember_portal_navigation_drag(ctx, &self.tabs)
    }

    fn complete_custom_navigation_drag(
        &mut self,
        ctx: &Context,
        target: Option<CrossWindowDropTarget>,
        position: Option<Pos2>,
        size: Vec2,
    ) -> bool {
        let Some(drag) = take_portal_navigation_drag(ctx) else {
            return false;
        };
        let disposition = target.as_ref().map_or(
            NavigationDisposition::Window(position, size),
            |destination| {
                NavigationDisposition::Pane(
                    destination.pane,
                    (!destination.join).then_some(destination.side),
                )
            },
        );
        if drag.drop_favorite(self, disposition) {
            ctx.request_repaint();
            return true;
        }
        let Some(open) = drag.open() else {
            return false;
        };
        let route = open.target().clone();
        let configure = |app: &mut MyApp, tab| drag.seed_tab(app, tab);
        if let Some(drop_target) = target {
            if drop_target.join {
                self.open_pane_tab_with(route, drop_target.pane, drag.source_tab, configure);
            } else {
                self.open_split_tab_with(
                    route,
                    drop_target.pane,
                    drop_target.side,
                    drag.source_tab,
                    configure,
                );
            }
        } else {
            self.open_new_window_tab_with(route, position, size, drag.source_tab, configure);
        }
        true
    }

    fn clear_custom_navigation_drag(&mut self, ctx: &Context) {
        clear_portal_navigation_drag(ctx);
    }
}

impl MyApp {
    pub fn draw_app(&mut self, ui: &mut Ui) {
        PortalShell::draw(self, ui);
    }

    fn close_secondary_window(&mut self, window_id: PortalWindowId) {
        if window_id.is_root() {
            return;
        }
        let tabs = self.tabs.tabs_in_window(window_id);
        if tabs.is_empty() {
            let _ = self.tabs.close_window(window_id);
            return;
        }
        self.confirm_work_item_leave(tabs, move |app| {
            let closed = app.tabs.close_window(window_id);
            for target in closed {
                if app.tabs.contains(&target) {
                    continue;
                }
                match target {
                    PortalTabTarget::LocalPath(path) => {
                        app.egui_config.open_dirs.remove(&path);
                    }
                    PortalTabTarget::Page(PortalPage::Accounts) => {
                        app.account_manager = Default::default();
                    }
                    _ => {}
                }
            }
            app.retain_open_tab_data();
            app.sync_azure_content();
        });
    }

    pub(crate) fn show_portal_tab(&mut self, ui: &mut Ui, target: PortalTabTarget) {
        let tab = self.tabs.active_id();
        let pane = self.tabs.active_pane();
        let standard_heading = target_has_standard_heading(&target);
        // Home places its account control beside the services heading.
        let show_picker = !matches!(
            target,
            PortalTabTarget::AuthorizationRequest { .. } | PortalTabTarget::RuleHistory(None)
        ) && !matches!(target.page(), PortalPage::Home | PortalPage::Favorites)
            && show_account_in_tab_header(&target);
        let has_resource_nav = target_has_resource_navigation(&target);
        let tabs_collapsed = self.tabs.pane_tabs_rail(pane).collapsed_vertically;
        let mut main = self.main_navigation_state(pane);
        let resource_collapsed = has_resource_nav
            && self
                .tabs
                .pane_resource_navigation(pane)
                .collapsed_vertically;
        let show_breadcrumbs = |app: &mut Self, ui: &mut Ui| {
            if app.tabs.navigation_bars_hidden(pane) {
                return false;
            }
            if app.show_portal_visit_breadcrumbs(ui) {
                return true;
            }
            app.load_portal_hierarchy_if_needed(&target);
            if show_picker && !standard_heading {
                app.account_page_header(ui, |app, ui| app.show_portal_breadcrumbs(ui, &target))
            } else {
                app.show_portal_breadcrumbs(ui, &target)
            }
        };
        let navigated = if tabs_collapsed || main.collapsed_vertically || resource_collapsed {
            let mut navigated = false;
            let mut tabs_rail = self.tabs.pane_tabs_rail(pane);
            let mut resource_rail =
                has_resource_nav.then(|| self.tabs.pane_resource_navigation(pane));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_space(6.0);
                if show_vertical_expand_controls(
                    ui,
                    &mut tabs_rail,
                    &mut main,
                    resource_rail.as_mut(),
                ) {
                    self.tabs.set_pane_tabs_rail(pane, tabs_rail);
                    self.set_main_navigation_state(pane, main);
                    if let Some(resource) = resource_rail {
                        self.tabs.set_pane_resource_navigation(pane, resource);
                    }
                }
                navigated = ui.vertical(|ui| show_breadcrumbs(self, ui)).inner;
            });
            navigated
        } else {
            show_breadcrumbs(self, ui)
        };
        if navigated || self.tabs.active_id() != tab {
            return;
        }
        let body_margin = target_body_margin(&target);
        if body_margin == Margin::ZERO {
            self.show_portal_tab_body(ui, tab, target, standard_heading, show_picker);
        } else {
            Frame::NONE.inner_margin(body_margin).show(ui, |ui| {
                self.show_portal_tab_body(ui, tab, target, standard_heading, show_picker);
            });
        }
    }

    fn show_portal_tab_body(
        &mut self,
        ui: &mut Ui,
        tab: PortalTabId,
        target: PortalTabTarget,
        standard_heading: bool,
        show_picker: bool,
    ) {
        if self.show_notebook_return(ui, tab, &target) {
            return;
        }
        if standard_heading {
            let title = |app: &mut MyApp, ui: &mut Ui| {
                let title = app.portal_tab_title(&target);
                let label = RichText::new(title.as_ref()).strong().size(22.0);
                if matches!(target, PortalTabTarget::Page(PortalPage::ResourceGroups)) {
                    ui.horizontal(|ui| {
                        ui.add(
                            eframe::egui::Image::new(crate::icons::page_icon(
                                PortalPage::ResourceGroups,
                            ))
                            .fit_to_exact_size(eframe::egui::Vec2::splat(30.)),
                        );
                        ui.label(label);
                    });
                } else {
                    ui.label(label);
                }
            };
            if show_picker {
                self.account_page_header(ui, title);
            } else {
                title(self, ui);
            }
            ui.add_space(20.0);
        }
        if self.tabs.active_id() != tab {
            return;
        }
        if target.page().is_shell_section() && show_shell_navigation(self, ui, &target) {
            return;
        }
        match target {
            PortalTabTarget::EntraGroupSelection {
                group_ids,
                authentication,
            } => self.show_group_selection_review(ui, group_ids, authentication),
            PortalTabTarget::Page(
                PortalPage::Entra
                | PortalPage::EntraUsers
                | PortalPage::EntraGroups
                | PortalPage::EntraAppRegistrations
                | PortalPage::EntraMyUser,
            )
            | PortalTabTarget::EntraUser(_)
            | PortalTabTarget::EntraUserSection { .. }
            | PortalTabTarget::EntraGroup(_)
            | PortalTabTarget::EntraGroupSection { .. }
            | PortalTabTarget::EntraAppRegistration(_)
            | PortalTabTarget::EntraServicePrincipal(_)
            | PortalTabTarget::EntraAppRegistrationSection { .. } => {
                show_entra_directory(self, ui, &target)
            }
            PortalTabTarget::ResourceGroup(id) => {
                scope_detail_ui(self, ui, &PortalResourceScope::ResourceGroup(id), None)
            }
            PortalTabTarget::Subscription(id) => {
                scope_detail_ui(self, ui, &PortalResourceScope::Subscription(id), None)
            }
            PortalTabTarget::ScopeView { scope, view } => {
                scope_detail_ui(self, ui, &scope, Some(view))
            }
            PortalTabTarget::ResourcesOfType(kind) => resources_of_type_ui(self, ui, &kind),
            PortalTabTarget::ManagementGroup(id) => {
                scope_detail_ui(self, ui, &PortalResourceScope::ManagementGroup(id), None)
            }
            PortalTabTarget::StorageAccount(id) => {
                scope_detail_ui(self, ui, &PortalResourceScope::StorageAccount(id), None)
            }
            PortalTabTarget::StorageContainer(id) => {
                Frame::NONE
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| storage_container_ui(self, ui, &id));
            }
            PortalTabTarget::Resource(id) => {
                scope_detail_ui(self, ui, &PortalResourceScope::Resource(id), None)
            }
            PortalTabTarget::ResourceOutput { resource, format } => {
                resource_output_ui(self, ui, &resource, format)
            }
            PortalTabTarget::Diagnostic { id, view } => DiagnosticPage::show(self, ui, id, view),
            PortalTabTarget::LocalPath(path) => local_path_ui(self, ui, &path),
            target @ (PortalTabTarget::Page(PortalPage::Excalidraw)
            | PortalTabTarget::CanvasFolders
            | PortalTabTarget::Canvas { .. }) => crate::canvas::show(self, ui, &target),
            PortalTabTarget::Page(PortalPage::Home) => portal_home(self, ui),
            PortalTabTarget::Page(PortalPage::Favorites) => self.show_favorites_manager(ui),
            target @ (PortalTabTarget::Page(PortalPage::History)
            | PortalTabTarget::TabHistory
            | PortalTabTarget::RuleHistory(None)
            | PortalTabTarget::AuthorizationRequest { .. }) => {
                self.show_history_resource(ui, &target)
            }
            target @ (PortalTabTarget::Chat { .. }
            | PortalTabTarget::RuleHistory(Some(_))
            | PortalTabTarget::RuleActivity { .. }
            | PortalTabTarget::RuleProfile { .. }
            | PortalTabTarget::ChatCreate
            | PortalTabTarget::Page(
                PortalPage::AgentChat
                | PortalPage::AgentChatModels
                | PortalPage::AgentChatTools
                | PortalPage::AgentChatPrompt,
            )) => show_agent_chat(self, ui, target),
            PortalTabTarget::Page(
                page @ (PortalPage::Notebooks | PortalPage::NotebookExamples),
            ) => show_notebooks_section(self, ui, page),
            PortalTabTarget::Page(PortalPage::Registry) | PortalTabTarget::Registry(_) => {
                let view = match target {
                    PortalTabTarget::Registry(view) => view,
                    _ => RegistryView::Types,
                };
                if let Some(open) = CentralPanel::default()
                    .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                    .show(ui, |ui| view.show(ui))
                    .inner
                {
                    open.apply(self);
                }
            }
            PortalTabTarget::Page(PortalPage::ShellCommands) => {
                CentralPanel::default()
                    .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 12)))
                    .show(ui, |ui| {
                        ui.heading("Shell commands");
                        if let Some(open) = ShellCommandDetails::show_catalogue(
                            ui,
                            self.mods.snapshot.as_ref(),
                            self.executor.cancellation(),
                        ) {
                            open.apply(self);
                        }
                    });
            }
            PortalTabTarget::Notebook { id, view } => show_notebook(self, ui, id, view),
            PortalTabTarget::Page(
                page
                @ (PortalPage::Pim | PortalPage::PimEntraRoles | PortalPage::PimAzureResources),
            ) => show_portal_pim(self, ui, page),
            PortalTabTarget::Page(
                PortalPage::About
                | PortalPage::Theme
                | PortalPage::ChatTheme
                | PortalPage::Logs
                | PortalPage::BackgroundWork
                | PortalPage::Accounts
                | PortalPage::AzureTenants
                | PortalPage::DemoMode,
            )
            | PortalTabTarget::AzureTenant(_) => show_portal_about(self, ui, &target),
            PortalTabTarget::ThemeResource { theme_id, section } => {
                show_portal_theme_resource(self, ui, &theme_id, section)
            }
            PortalTabTarget::Page(
                page @ (PortalPage::Auditing
                | PortalPage::AzureDevOpsAudit
                | PortalPage::StorageAccountAudit),
            ) => show_portal_auditing(self, ui, page),
            PortalTabTarget::Page(
                PortalPage::Resources
                | PortalPage::Subscriptions
                | PortalPage::StorageAccounts
                | PortalPage::ContainerRegistries
                | PortalPage::KeyVaults,
            ) => resources_ui(self, ui),
            PortalTabTarget::Page(PortalPage::ResourceGroups) => resource_groups_ui(self, ui),
            PortalTabTarget::Page(PortalPage::Tags) => azure_tags_inventory_ui(self, ui),
            PortalTabTarget::Page(PortalPage::ManagementGroups) => management_groups_ui(self, ui),
            PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations) => {
                azure_devops_organizations_ui(self, ui)
            }
            PortalTabTarget::AzureDevOpsOrganization { organization, view } => {
                show_azure_devops_organization(self, ui, &organization, view)
            }
            PortalTabTarget::AzureDevOpsProject {
                organization,
                project,
                view,
            } => show_azure_devops_project(self, ui, &organization, project, view),
            PortalTabTarget::AzureDevOpsPipeline {
                organization,
                project,
                definition_id,
                view,
            } => show_azure_devops_pipeline(self, ui, &organization, project, definition_id, &view),
            PortalTabTarget::AzureDevOpsPipelineRun(run) => {
                show_azure_devops_pipeline_run(self, ui, &run);
            }
            PortalTabTarget::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => show_azure_devops_work_item(self, ui, &organization, project, id),
            PortalTabTarget::Page(PortalPage::HelixServers) => show_helix_servers(self, ui),
            PortalTabTarget::HelixServer { server, view } => {
                show_helix_server(self, ui, &server, &view)
            }
            PortalTabTarget::Page(PortalPage::StartingPoints) => starting_points_ui(self, ui),
            PortalTabTarget::Page(PortalPage::SelectedItems) => selected_items_ui(self, ui),
            PortalTabTarget::Page(PortalPage::Mods)
            | PortalTabTarget::ModAdd
            | PortalTabTarget::ModVersion(_) => {
                crate::mod_navigation::show_mod_section(self, ui, &target);
            }
            PortalTabTarget::Operation { owner, address } => {
                self.show_operation_page(ui, owner, *address)
            }
            PortalTabTarget::Page(PortalPage::WorkDirs) => {
                let mut response = None;
                work_dirs_ui(self, ui, &mut response);
                if let Some(DNDResponse {
                    source_index,
                    destination_index,
                }) = response
                {
                    if let Some(item) = self.work_dirs_config.work_dirs.remove_index(source_index) {
                        let destination_index = destination_index
                            .saturating_sub(usize::from(source_index < destination_index))
                            .min(self.work_dirs_config.work_dirs.len());
                        self.work_dirs_config
                            .work_dirs
                            .shift_insert(destination_index, item);
                    } else {
                        tracing::warn!(source_index, "Dragged work directory no longer exists");
                    }
                }
            }
            PortalTabTarget::Page(PortalPage::FileDrop) => {
                ui.label("Drop Terraform files or directories into the window to open them.");
            }
        }
    }
}

/// Single authoritative declaration of whether `target` renders a context-specific
/// Resource navigation sidebar.
///
/// Exhaustive over every [`PortalTabTarget`] and [`PortalPage`] variant so adding a new
/// route requires declaring its chrome structure explicitly rather than inheriting an
/// unintended outer margin.
pub(crate) fn target_has_resource_navigation(target: &PortalTabTarget) -> bool {
    match target {
        PortalTabTarget::Page(page) => match page {
            PortalPage::Entra
            | PortalPage::EntraUsers
            | PortalPage::EntraGroups
            | PortalPage::EntraAppRegistrations
            | PortalPage::EntraMyUser
            | PortalPage::About
            | PortalPage::Theme
            | PortalPage::ChatTheme
            | PortalPage::Logs
            | PortalPage::BackgroundWork
            | PortalPage::Accounts
            | PortalPage::AzureTenants
            | PortalPage::DemoMode
            | PortalPage::Auditing
            | PortalPage::AzureDevOpsAudit
            | PortalPage::StorageAccountAudit
            | PortalPage::Pim
            | PortalPage::PimEntraRoles
            | PortalPage::PimAzureResources
            | PortalPage::AgentChat
            | PortalPage::Notebooks
            | PortalPage::NotebookExamples
            | PortalPage::AgentChatModels
            | PortalPage::AgentChatTools
            | PortalPage::AgentChatPrompt
            | PortalPage::ShellCommands
            | PortalPage::Registry
            | PortalPage::Mods
            | PortalPage::Excalidraw
            | PortalPage::History => true,
            PortalPage::Home
            | PortalPage::Favorites
            | PortalPage::Resources
            | PortalPage::Subscriptions
            | PortalPage::ResourceGroups
            | PortalPage::ManagementGroups
            | PortalPage::StorageAccounts
            | PortalPage::ContainerRegistries
            | PortalPage::KeyVaults
            | PortalPage::AzureDevOpsOrganizations
            | PortalPage::StartingPoints
            | PortalPage::SelectedItems
            | PortalPage::WorkDirs
            | PortalPage::FileDrop
            | PortalPage::Tags
            | PortalPage::HelixServers => false,
        },
        PortalTabTarget::Chat { .. }
        | PortalTabTarget::TabHistory
        | PortalTabTarget::AuthorizationRequest { .. }
        | PortalTabTarget::RuleActivity { .. }
        | PortalTabTarget::RuleHistory(_)
        | PortalTabTarget::RuleProfile { .. }
        | PortalTabTarget::ChatCreate
        | PortalTabTarget::ResourceGroup(_)
        | PortalTabTarget::Subscription(_)
        | PortalTabTarget::ScopeView { .. }
        | PortalTabTarget::ManagementGroup(_)
        | PortalTabTarget::StorageAccount(_)
        | PortalTabTarget::Resource(_)
        | PortalTabTarget::EntraUser(_)
        | PortalTabTarget::EntraUserSection { .. }
        | PortalTabTarget::EntraGroupSelection { .. }
        | PortalTabTarget::EntraGroup(_)
        | PortalTabTarget::EntraGroupSection { .. }
        | PortalTabTarget::EntraAppRegistration(_)
        | PortalTabTarget::EntraAppRegistrationSection { .. }
        | PortalTabTarget::AzureTenant(_)
        | PortalTabTarget::AzureDevOpsOrganization { .. }
        | PortalTabTarget::AzureDevOpsProject { .. }
        | PortalTabTarget::AzureDevOpsPipeline { .. }
        | PortalTabTarget::HelixServer { .. }
        | PortalTabTarget::Diagnostic { .. }
        | PortalTabTarget::Registry(_)
        | PortalTabTarget::Operation { .. }
        | PortalTabTarget::ModAdd
        | PortalTabTarget::ModVersion(_)
        | PortalTabTarget::Notebook { .. }
        | PortalTabTarget::CanvasFolders
        | PortalTabTarget::Canvas { .. }
        | PortalTabTarget::ThemeResource { .. } => true,
        PortalTabTarget::ResourcesOfType(_)
        | PortalTabTarget::ResourceOutput { .. }
        | PortalTabTarget::LocalPath(_)
        | PortalTabTarget::StorageContainer(_)
        | PortalTabTarget::EntraServicePrincipal(_)
        | PortalTabTarget::AzureDevOpsWorkItem { .. }
        | PortalTabTarget::AzureDevOpsPipelineRun(_) => false,
    }
}

/// Inner margin applied around flat view bodies inside `show_portal_tab` after
/// rendering breadcrumbs.
///
/// Every route with [`target_has_resource_navigation`] (as well as `Home` and
/// self-framed detail pages) unconditionally returns [`Margin::ZERO`] so Resource
/// navigation sidebars and full-bleed headers can never acquire an outer inset.
pub(crate) fn target_body_margin(target: &PortalTabTarget) -> Margin {
    if target_has_resource_navigation(target) {
        return Margin::ZERO;
    }
    match target {
        PortalTabTarget::Page(PortalPage::Home | PortalPage::Favorites)
        | PortalTabTarget::ResourceOutput { .. }
        | PortalTabTarget::StorageContainer(_)
        | PortalTabTarget::EntraServicePrincipal(_)
        | PortalTabTarget::AzureDevOpsWorkItem { .. }
        | PortalTabTarget::AzureDevOpsPipelineRun(_) => Margin::ZERO,
        PortalTabTarget::Page(_)
        | PortalTabTarget::ResourcesOfType(_)
        | PortalTabTarget::LocalPath(_) => Margin::symmetric(16, 12),
        // All remaining variants are resource-navigation routes handled above.
        PortalTabTarget::Chat { .. }
        | PortalTabTarget::TabHistory
        | PortalTabTarget::AuthorizationRequest { .. }
        | PortalTabTarget::RuleActivity { .. }
        | PortalTabTarget::RuleHistory(_)
        | PortalTabTarget::RuleProfile { .. }
        | PortalTabTarget::ChatCreate
        | PortalTabTarget::ResourceGroup(_)
        | PortalTabTarget::Subscription(_)
        | PortalTabTarget::ScopeView { .. }
        | PortalTabTarget::ManagementGroup(_)
        | PortalTabTarget::StorageAccount(_)
        | PortalTabTarget::Resource(_)
        | PortalTabTarget::EntraUser(_)
        | PortalTabTarget::EntraUserSection { .. }
        | PortalTabTarget::EntraGroupSelection { .. }
        | PortalTabTarget::EntraGroup(_)
        | PortalTabTarget::EntraGroupSection { .. }
        | PortalTabTarget::EntraAppRegistration(_)
        | PortalTabTarget::EntraAppRegistrationSection { .. }
        | PortalTabTarget::AzureTenant(_)
        | PortalTabTarget::AzureDevOpsOrganization { .. }
        | PortalTabTarget::AzureDevOpsProject { .. }
        | PortalTabTarget::AzureDevOpsPipeline { .. }
        | PortalTabTarget::HelixServer { .. }
        | PortalTabTarget::Diagnostic { .. }
        | PortalTabTarget::Registry(_)
        | PortalTabTarget::Operation { .. }
        | PortalTabTarget::ModAdd
        | PortalTabTarget::ModVersion(_)
        | PortalTabTarget::Notebook { .. }
        | PortalTabTarget::CanvasFolders
        | PortalTabTarget::Canvas { .. }
        | PortalTabTarget::ThemeResource { .. } => Margin::ZERO,
    }
}

pub(crate) fn target_has_standard_heading(target: &PortalTabTarget) -> bool {
    !target_has_resource_navigation(target)
        && !matches!(
            target,
            PortalTabTarget::Page(PortalPage::Home | PortalPage::Favorites)
                | PortalTabTarget::StorageContainer(_)
                | PortalTabTarget::EntraServicePrincipal(_)
                | PortalTabTarget::AzureDevOpsPipelineRun(_)
                | PortalTabTarget::AzureDevOpsWorkItem { .. }
        )
}

pub(crate) fn show_account_in_tab_header(target: &PortalTabTarget) -> bool {
    match target {
        PortalTabTarget::AzureTenant(_)
        | PortalTabTarget::AzureDevOpsProject { .. }
        | PortalTabTarget::AzureDevOpsPipeline { .. }
        | PortalTabTarget::AzureDevOpsPipelineRun(_)
        | PortalTabTarget::AzureDevOpsWorkItem { .. } => true,
        PortalTabTarget::AzureDevOpsOrganization { view, .. } => {
            *view != PortalAzureDevOpsOrganizationView::Overview
        }
        target => {
            let page = target.page();
            page.is_entra()
                || page.is_audit_section()
                || page.is_pim_section()
                || matches!(
                    page,
                    PortalPage::Home
                        | PortalPage::Resources
                        | PortalPage::Subscriptions
                        | PortalPage::ResourceGroups
                        | PortalPage::ManagementGroups
                        | PortalPage::StorageAccounts
                        | PortalPage::ContainerRegistries
                        | PortalPage::KeyVaults
                        | PortalPage::Tags
                        | PortalPage::StartingPoints
                        | PortalPage::SelectedItems
                        | PortalPage::History
                )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authorization_request_view::AuthorizationRequestView;
    use crate::canvas::CanvasView;
    use crate::chat_view::ChatView;
    use crate::entra_application_registration_section::EntraApplicationRegistrationSection;
    use crate::entra_group_section::EntraGroupSection;
    use crate::entra_user_section::EntraUserSection;
    use crate::entra_user_subject::EntraUserSubject;
    use crate::notebook_view::NotebookView;
    use crate::portal_azure_devops_pipeline_run_target::PortalAzureDevOpsPipelineRunTarget;
    use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
    use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
    use crate::portal_helix_server_view::PortalHelixServerView;
    use crate::portal_resource_output_target::PortalResourceOutputTarget;
    use crate::portal_scope_view::PortalScopeView;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_azure::AzureResourceGroupId;
    use cloud_terrastodon_azure::AzureStorageAccountBlobContainerId;
    use cloud_terrastodon_azure::AzureStorageAccountId;
    use cloud_terrastodon_azure::AzureTenantId;
    use cloud_terrastodon_azure::EntraApplicationObjectId;
    use cloud_terrastodon_azure::EntraGroupId;
    use cloud_terrastodon_azure::EntraServicePrincipalObjectId;
    use cloud_terrastodon_azure::EntraUserId;
    use cloud_terrastodon_azure::ManagementGroupId;
    use cloud_terrastodon_azure::ResourceType;
    use cloud_terrastodon_azure::ScopeImpl;
    use cloud_terrastodon_azure::SubscriptionId;
    use cloud_terrastodon_azure::uuid::Uuid;
    use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
    use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
    use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
    use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
    use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
    use cloud_terrastodon_excalidraw::CanvasId;
    use cloud_terrastodon_shell::AgentChatThreadId;
    use cloud_terrastodon_shell::AgentRuleId;
    use cloud_terrastodon_shell::CommandProfileId;
    use cloud_terrastodon_shell::NotebookId;
    use cloud_terrastodon_shell::OperationAddress;
    use cloud_terrastodon_shell::RuleCheckId;
    use cloud_terrastodon_shell::TablePresentation;
    use cloud_terrastodon_ui_shell::shell_theme_id::ShellThemeId;
    use cloud_terrastodon_ui_shell::shell_theme_section::ShellThemeSection;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::RawInput;
    use std::path::PathBuf;

    #[test]
    fn every_resource_navigation_and_full_bleed_route_has_zero_body_margin() -> eyre::Result<()> {
        // Exhaustively verify every PortalPage variant is represented in PortalPage::ALL.
        for page in PortalPage::ALL {
            let target = PortalTabTarget::Page(page);
            let has_nav = target_has_resource_navigation(&target);
            let margin = target_body_margin(&target);
            if has_nav {
                assert_eq!(
                    margin,
                    Margin::ZERO,
                    "Resource-navigation page {page:?} must never receive an outer body margin"
                );
                assert!(
                    !target_has_standard_heading(&target),
                    "Resource-navigation page {page:?} must not render a flat standard heading"
                );
            }
            if matches!(
                page,
                PortalPage::Home
                    | PortalPage::Favorites
                    | PortalPage::History
                    | PortalPage::Excalidraw
            ) {
                assert_eq!(margin, Margin::ZERO, "Page {page:?} must have Margin::ZERO");
            }
            if page.is_entra()
                || page.is_about_section()
                || page.is_audit_section()
                || page.is_pim_section()
                || page.is_shell_section()
            {
                assert!(has_nav, "Section page {page:?} must report resource nav");
                assert_eq!(margin, Margin::ZERO);
            }
        }
        assert_eq!(
            target_body_margin(&PortalTabTarget::Page(PortalPage::Subscriptions)),
            Margin::symmetric(16, 12)
        );
        assert_eq!(
            target_body_margin(&PortalTabTarget::Page(PortalPage::ResourceGroups)),
            Margin::symmetric(16, 12)
        );

        let sub = SubscriptionId::new(Uuid::nil());
        let rg = AzureResourceGroupId::try_new("00000000-0000-0000-0000-000000000001", "rg")?;
        let mg = ManagementGroupId::from_name("mg");
        let sa = AzureStorageAccountId::try_new(rg.clone(), "sa123456")?;
        let container = AzureStorageAccountBlobContainerId {
            storage_account_id: sa.clone(),
            container_name: "blobs".parse()?,
        };
        let org: AzureDevOpsOrganizationUrl = "example".parse()?;
        let project: AzureDevOpsProjectId = "00000000-0000-0000-0000-000000000002".parse()?;
        let profile: CommandProfileId = "default".parse()?;
        let rule: AgentRuleId = "rule-1".parse()?;
        let check = RuleCheckId::new();
        let canvas_id = CanvasId::new();
        let samples = [
            PortalTabTarget::ChatCreate,
            PortalTabTarget::TabHistory,
            PortalTabTarget::AuthorizationRequest {
                check,
                view: AuthorizationRequestView::Overview,
            },
            PortalTabTarget::RuleHistory(None),
            PortalTabTarget::RuleActivity {
                profile: profile.clone(),
                rule: rule.clone(),
            },
            PortalTabTarget::RuleProfile {
                profile,
                rule: Some(rule),
            },
            PortalTabTarget::Chat {
                id: AgentChatThreadId::new(),
                view: ChatView::Conversation,
            },
            PortalTabTarget::Registry(RegistryView::Types),
            PortalTabTarget::ModAdd,
            PortalTabTarget::ModVersion("mod@12345678".to_owned()),
            PortalTabTarget::Operation {
                owner: "mod".to_owned(),
                address: Box::new(OperationAddress {
                    pipeline: None,
                    source: vec!["demo".to_owned()],
                    table: TablePresentation::default(),
                }),
            },
            PortalTabTarget::Page(PortalPage::Excalidraw),
            PortalTabTarget::ResourceGroup(rg.clone()),
            PortalTabTarget::Subscription(sub),
            PortalTabTarget::ScopeView {
                scope: PortalResourceScope::Subscription(sub),
                view: PortalScopeView::ActivityLog,
            },
            PortalTabTarget::ResourcesOfType(
                ResourceType::MICROSOFT_DOT_RESOURCES_SLASH_SUBSCRIPTIONS,
            ),
            PortalTabTarget::ManagementGroup(mg),
            PortalTabTarget::StorageAccount(sa),
            PortalTabTarget::Resource(Box::new(ScopeImpl::ResourceGroup(rg))),
            PortalTabTarget::EntraUser(EntraUserId::new(Uuid::nil())),
            PortalTabTarget::EntraGroup(EntraGroupId::new(Uuid::nil())),
            PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::Scope(PortalResourceScope::Subscription(sub)),
                format: OutputFormat::Json,
            },
            PortalTabTarget::LocalPath(PathBuf::from("example")),
            PortalTabTarget::EntraAppRegistration(EntraApplicationObjectId::new(Uuid::nil())),
            PortalTabTarget::StorageContainer(container),
            PortalTabTarget::AzureDevOpsOrganization {
                organization: Box::new(org.clone()),
                view: PortalAzureDevOpsOrganizationView::Overview,
            },
            PortalTabTarget::AzureTenant(AzureTenantId::new(Uuid::nil())),
            PortalTabTarget::AzureDevOpsProject {
                organization: Box::new(org.clone()),
                project,
                view: PortalAzureDevOpsProjectView::Overview,
            },
            PortalTabTarget::HelixServer {
                server: "helix.example.com".parse()?,
                view: PortalHelixServerView::Overview,
            },
            PortalTabTarget::EntraGroupSection {
                group_id: EntraGroupId::new(Uuid::nil()),
                section: EntraGroupSection::Overview,
            },
            PortalTabTarget::EntraUserSection {
                user: EntraUserSubject::SignedIn,
                section: EntraUserSection::Overview,
            },
            PortalTabTarget::EntraAppRegistrationSection {
                id: EntraApplicationObjectId::new(Uuid::nil()),
                section: EntraApplicationRegistrationSection::Overview,
            },
            PortalTabTarget::EntraServicePrincipal(EntraServicePrincipalObjectId::new(Uuid::nil())),
            PortalTabTarget::AzureDevOpsPipeline {
                organization: Box::new(org.clone()),
                project,
                definition_id: AzureDevOpsBuildDefinitionId::new(1)?,
                view: PortalAzureDevOpsPipelineView::RunHistory,
            },
            PortalTabTarget::AzureDevOpsWorkItem {
                organization: Box::new(org.clone()),
                project,
                id: AzureDevOpsWorkItemId::new(1)?,
            },
            PortalTabTarget::AzureDevOpsPipelineRun(Box::new(PortalAzureDevOpsPipelineRunTarget {
                organization: org,
                project,
                definition_id: AzureDevOpsBuildDefinitionId::new(1)?,
                build_id: AzureDevOpsBuildId::new(1)?,
            })),
            PortalTabTarget::Notebook {
                id: NotebookId::new(),
                view: NotebookView::Editor,
            },
            PortalTabTarget::ThemeResource {
                theme_id: ShellThemeId::azure_dark(),
                section: ShellThemeSection::Overview,
            },
            PortalTabTarget::CanvasFolders,
            PortalTabTarget::Canvas {
                id: canvas_id,
                view: CanvasView::Editor,
            },
        ];
        for sample in &samples {
            if target_has_resource_navigation(sample) {
                assert_eq!(
                    target_body_margin(sample),
                    Margin::ZERO,
                    "Resource-navigation target {sample:?} must have Margin::ZERO"
                );
            }
        }
        assert_eq!(
            target_body_margin(&PortalTabTarget::LocalPath(PathBuf::from("example"))),
            Margin::symmetric(16, 12)
        );
        assert_eq!(
            target_body_margin(&PortalTabTarget::ResourcesOfType(
                ResourceType::MICROSOFT_DOT_RESOURCES_SLASH_SUBSCRIPTIONS
            )),
            Margin::symmetric(16, 12)
        );
        Ok(())
    }

    #[test]
    fn custom_portal_nav_drag_retains_window_origin_and_payload_across_dnd_clear() {
        let ctx = Context::default();
        let mut tabs = PortalTabs::default();
        let secondary_window = tabs.open_in_new_window(
            PortalTabTarget::Page(PortalPage::Excalidraw),
            None,
            Vec2::new(800.0, 600.0),
        );
        let secondary_tab = tabs.window(secondary_window).unwrap().active;

        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0));
        let run = |events| {
            let mut pos = Pos2::ZERO;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.button("Subscriptions");
                    pos = response.rect.center();
                    PortalNavigationDrag::page(&response, PortalPage::Subscriptions, |drag| {
                        drag.title = "Subscriptions".to_owned();
                        drag.source_tab = Some(secondary_tab);
                    });
                },
            );
            output.textures_delta.clear();
            pos
        };
        let button_pos = run(vec![]);
        run(vec![
            Event::PointerMoved(button_pos),
            Event::PointerButton {
                pos: button_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]);
        run(vec![Event::PointerMoved(button_pos + Vec2::new(30.0, 0.0))]);

        let metadata = remember_portal_navigation_drag(&ctx, &tabs)
            .expect("active PortalNavigationDrag should expose custom drag metadata");
        assert_eq!(metadata.source_window, secondary_window);
        assert_eq!(metadata.title, "Subscriptions");

        // Even if egui clears DragAndDrop before the cross-window release completes,
        // `take_portal_navigation_drag` still recovers the retained payload once.
        let _ = DragAndDrop::take_payload::<PortalNavigationDrag>(&ctx);
        let recovered = take_portal_navigation_drag(&ctx)
            .expect("retained PortalNavigationDrag should survive DnD clear");
        assert_eq!(
            recovered.open().unwrap().target(),
            &PortalTabTarget::Page(PortalPage::Subscriptions)
        );
        assert_eq!(recovered.source_tab, Some(secondary_tab));
        assert!(take_portal_navigation_drag(&ctx).is_none());

        // Clearing removes any retained payload cleanly.
        ctx.data_mut(|data| {
            data.insert_temp(Id::new(CT_CROSS_WINDOW_NAV_DRAG_KEY), recovered);
        });
        clear_portal_navigation_drag(&ctx);
        assert!(take_portal_navigation_drag(&ctx).is_none());
    }
}
