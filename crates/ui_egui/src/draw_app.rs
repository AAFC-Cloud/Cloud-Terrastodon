use crate::agent_chat::show_agent_chat;
use crate::app::MyApp;
use crate::azure_tags_inventory_ui::azure_tags_inventory_ui;
use crate::cross_window_tab_drag::CrossWindowTabDrag;
use crate::entra_directory_ui::show_entra_directory;
use crate::file_drag_and_drop::ui_file_drag_and_drop;
use crate::icons::portal_target_icon_in;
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
use crate::sidebar_expansion_toggle::sidebar_vertical_expand_button;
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
use cloud_terrastodon_ui_shell::portal_shell::PortalShell;
use cloud_terrastodon_ui_shell::portal_shell_host::PortalShellHost;
use cloud_terrastodon_ui_shell::shell_icon::ShellIcon;
use eframe::egui::Area;
use eframe::egui::CentralPanel;
use eframe::egui::Context;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Margin;
use eframe::egui::Order;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::borrow::Cow;
use std::time::Instant;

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

    fn show_pane_content(
        &mut self,
        ui: &mut Ui,
        _window: PortalWindowId,
        _pane: PortalPaneId,
        _tab: PortalTabId,
        route: &PortalTabTarget,
    ) {
        let margin = match route {
            PortalTabTarget::Page(page)
                if !matches!(page, PortalPage::Home | PortalPage::History)
                    && !page.is_entra()
                    && !page.is_about_section()
                    && !page.is_audit_section()
                    && !page.is_pim_section()
                    && !page.is_shell_section() =>
            {
                Margin::symmetric(16, 12)
            }
            PortalTabTarget::ResourcesOfType(_) | PortalTabTarget::LocalPath(_) => {
                Margin::symmetric(16, 12)
            }
            _ => Margin::ZERO,
        };
        Frame::NONE.inner_margin(margin).show(ui, |ui| {
            self.show_portal_tab(ui, route.clone());
        });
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
        let target = drag.open.target().clone();
        let configure = |app: &mut MyApp, tab| drag.seed_tab(app, tab);
        if let Some(side) = split {
            self.open_split_tab_with(target, destination, side, drag.source_tab, configure);
        } else {
            self.open_pane_tab_with(target, destination, drag.source_tab, configure);
        }
        ui.ctx().request_repaint();
        true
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
        let standard_heading = target.page() != PortalPage::Excalidraw
            && !target.page().is_entra()
            && !target.page().is_about_section()
            && !target.page().is_audit_section()
            && !target.page().is_pim_section()
            && !target.page().is_shell_section()
            && target.page() != PortalPage::History
            && !matches!(
                target,
                PortalTabTarget::Page(PortalPage::Home)
                    | PortalTabTarget::ResourceGroup(_)
                    | PortalTabTarget::Subscription(_)
                    | PortalTabTarget::ScopeView { .. }
                    | PortalTabTarget::ManagementGroup(_)
                    | PortalTabTarget::StorageAccount(_)
                    | PortalTabTarget::StorageContainer(_)
                    | PortalTabTarget::Resource(_)
                    | PortalTabTarget::AzureDevOpsOrganization { .. }
                    | PortalTabTarget::AzureDevOpsProject { .. }
                    | PortalTabTarget::AzureDevOpsPipeline { .. }
                    | PortalTabTarget::AzureDevOpsPipelineRun(_)
                    | PortalTabTarget::AzureDevOpsWorkItem { .. }
                    | PortalTabTarget::HelixServer { .. }
                    | PortalTabTarget::ThemeResource { .. }
            );
        // Home places its account control beside the services heading.
        let show_picker = !matches!(
            target,
            PortalTabTarget::AuthorizationRequest { .. } | PortalTabTarget::RuleHistory(None)
        ) && target.page() != PortalPage::Home
            && show_account_in_tab_header(&target);
        let tabs_collapsed = self.tabs.pane_tabs_rail(pane).collapsed_vertically;
        let mut main = self.main_navigation_state(pane);
        let resource_collapsed = target_has_resource_navigation(&target)
            && self
                .tabs
                .pane_resource_navigation(pane)
                .collapsed_vertically;
        let navigated = if tabs_collapsed || main.collapsed_vertically || resource_collapsed {
            let mut navigated = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_space(6.0);
                if tabs_collapsed {
                    let mut sidebar = self.tabs.pane_tabs_rail(pane);
                    sidebar_vertical_expand_button(
                        ui,
                        &mut sidebar.collapsed_vertically,
                        "browser tabs",
                        true,
                    );
                    self.tabs.set_pane_tabs_rail(pane, sidebar);
                }
                if main.collapsed_vertically {
                    sidebar_vertical_expand_button(
                        ui,
                        &mut main.collapsed_vertically,
                        "main navigation",
                        false,
                    );
                    self.set_main_navigation_state(pane, main);
                }
                if resource_collapsed {
                    let mut sidebar = self.tabs.pane_resource_navigation(pane);
                    sidebar_vertical_expand_button(
                        ui,
                        &mut sidebar.collapsed_vertically,
                        "section navigation",
                        false,
                    );
                    self.tabs.set_pane_resource_navigation(pane, sidebar);
                }
                ui.vertical(|ui| {
                    if self.show_portal_visit_breadcrumbs(ui) {
                        navigated = true;
                        return;
                    }
                    self.load_portal_hierarchy_if_needed(&target);
                    navigated = if show_picker && !standard_heading {
                        self.account_page_header(ui, |app, ui| {
                            app.show_portal_breadcrumbs(ui, &target)
                        })
                    } else {
                        self.show_portal_breadcrumbs(ui, &target)
                    };
                });
            });
            navigated
        } else {
            if self.show_portal_visit_breadcrumbs(ui) {
                return;
            }
            self.load_portal_hierarchy_if_needed(&target);
            if show_picker && !standard_heading {
                self.account_page_header(ui, |app, ui| app.show_portal_breadcrumbs(ui, &target))
            } else {
                self.show_portal_breadcrumbs(ui, &target)
            }
        };
        if navigated || self.tabs.active_id() != tab {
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
            PortalTabTarget::LocalPath(path) => local_path_ui(self, ui, &path),
            target @ (PortalTabTarget::Page(PortalPage::Excalidraw)
            | PortalTabTarget::CanvasFolders
            | PortalTabTarget::Canvas { .. }) => crate::canvas::show(self, ui, &target),
            PortalTabTarget::Page(PortalPage::Home) => portal_home(self, ui),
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

pub(crate) fn target_has_resource_navigation(target: &PortalTabTarget) -> bool {
    match target {
        PortalTabTarget::Page(page) => {
            page.is_entra()
                || page.is_about_section()
                || page.is_audit_section()
                || page.is_pim_section()
                || page.is_shell_section()
                || *page == PortalPage::Excalidraw
                || *page == PortalPage::History
        }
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
        | PortalTabTarget::EntraGroup(_)
        | PortalTabTarget::EntraGroupSection { .. }
        | PortalTabTarget::EntraAppRegistration(_)
        | PortalTabTarget::EntraAppRegistrationSection { .. }
        | PortalTabTarget::AzureTenant(_)
        | PortalTabTarget::AzureDevOpsOrganization { .. }
        | PortalTabTarget::AzureDevOpsProject { .. }
        | PortalTabTarget::AzureDevOpsPipeline { .. }
        | PortalTabTarget::HelixServer { .. }
        | PortalTabTarget::Registry(_)
        | PortalTabTarget::Operation { .. }
        | PortalTabTarget::ModAdd
        | PortalTabTarget::ModVersion(_)
        | PortalTabTarget::Notebook { .. }
        | PortalTabTarget::CanvasFolders
        | PortalTabTarget::Canvas { .. }
        | PortalTabTarget::ThemeResource { .. } => true,
        _ => false,
    }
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
