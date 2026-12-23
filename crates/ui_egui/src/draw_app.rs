use crate::agent_chat::show_agent_chat;
use crate::app::MyApp;
use crate::azure_tags_inventory_ui::azure_tags_inventory_ui;
use crate::cross_window_tab_drag::CrossWindowTabDrag;
use crate::entra_directory_ui::show_entra_directory;
use crate::file_drag_and_drop::ui_file_drag_and_drop;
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
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_page::PortalPage;
use crate::portal_pim::show_portal_pim;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_drag::PortalTabDrag;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_window::PortalWindow;
use crate::portal_window_id::PortalWindowId;
use crate::registry_view::RegistryView;
use crate::resource_output_ui::resource_output_ui;
use crate::scope_detail::scope_detail_ui;
use crate::shell_command_details::ShellCommandDetails;
use crate::shell_navigation::show_shell_navigation;
use crate::sidebar_expansion_toggle::sidebar_vertical_expand_button;
use crate::status_bar_presentation::StatusBarPresentation;
use crate::storage_explorer_ui::storage_container_ui;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use crate::ui_theme_colors::UiThemeColors;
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
use eframe::egui::CentralPanel;
use eframe::egui::Context;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::Ui;
use eframe::egui::ViewportBuilder;
use eframe::egui::ViewportCommand;
use std::time::Instant;

impl MyApp {
    pub fn draw_app(&mut self, ui: &mut Ui) {
        self.poll_agent_chat(ui.ctx());
        crate::notebook_ui::poll_notebook_runs(self, ui.ctx());
        // Keep placement consistent across all panes and windows for this frame, even
        // when a menu changes the preference midway through rendering.
        self.tabs.navigation = PortalNavigationPreferences::load(ui.ctx());
        let appearance = UiAppearancePreferences::load(ui.ctx());
        let system_dark = matches!(ui.ctx().system_theme(), Some(eframe::egui::Theme::Dark));
        ui.ctx().set_visuals(appearance.theme.visuals(system_dark));
        let activity_now = Instant::now();
        self.prepare_activity_frame(activity_now);

        let focused_window = self.tabs.active_window();
        self.draw_portal_window(ui, PortalWindowId::ROOT, activity_now);
        ui_file_drag_and_drop(self, ui.ctx());

        let secondary_ids = self.tabs.secondary_window_ids();
        let mut closing_windows = Vec::new();
        for window_id in secondary_ids {
            let Some((title, initial_position, initial_size)) =
                self.tabs.window(window_id).map(|window| {
                    let active_title = self.tabs.tab(window.active).map_or_else(
                        || window_id.label(),
                        |tab| self.portal_tab_title(tab.target()).into_owned(),
                    );
                    (
                        format!("{active_title} — Cloud Terrastodon"),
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
            if let Some(pos) = initial_position {
                builder = builder.with_position(pos);
            }
            ui.ctx()
                .show_viewport_immediate(window_id.viewport_id(), builder, |ui, _class| {
                    self.draw_portal_window(ui, window_id, activity_now);
                    if ui.input(|input| input.viewport().close_requested()) {
                        closing_windows.push(window_id);
                    }
                });
        }
        for window_id in closing_windows {
            self.close_secondary_window(window_id);
        }

        // Restore the last active window if it still exists so host window-control
        // queries see the user's focused window cleanly.
        if self.tabs.window(focused_window).is_some() {
            self.tabs.set_active_window_for_render(focused_window);
            self.sync_azure_content();
        }

        self.update_cross_window_tab_drag(ui.ctx());
        self.agent_chat.retain_visible_editors(&self.tabs);
        self.operation_pages.retain(|tab, page| {
            self.tabs
                .tab(*tab)
                .is_some_and(|t| t.ui.generation == page.generation)
        });
        self.finish_activity_frame(ui.ctx(), activity_now);
    }

    fn draw_portal_window(
        &mut self,
        ui: &mut Ui,
        window_id: PortalWindowId,
        activity_now: Instant,
    ) {
        if let Some(window) = self.tabs.window_mut(window_id) {
            window.update_viewport_metrics(ui.ctx());
        }
        self.tabs.set_active_window_for_render(window_id);
        self.sync_azure_content();
        let focused = ui.input(|input| input.focused);
        if focused && self.work_item_leave.is_none() {
            self.handle_history_input(ui);
            self.handle_portal_tab_shortcuts(ui);
        }
        let status_bar = self.tabs.navigation.status_bar;
        let status_bar_per_pane = self.tabs.navigation.status_bar_per_pane;
        let appearance = UiAppearancePreferences::load(ui.ctx());
        let system_dark = matches!(ui.ctx().system_theme(), Some(eframe::egui::Theme::Dark));
        let window_visuals = appearance.effective_theme(window_id).visuals(system_dark);
        let central_fill = UiThemeColors::central_panel_fill(&window_visuals);
        ui.push_id(("portal-window", window_id), |ui| {
            ui.style_mut().visuals = window_visuals;
            if !self.tabs.navigation.toolbar_per_pane {
                self.portal_browser_toolbar(ui, focused);
            }
            if !self.tabs.navigation.main_per_pane {
                self.portal_navigation(ui);
            }
            if status_bar == StatusBarPresentation::Docked && !status_bar_per_pane {
                self.show_status_bar(ui, activity_now);
            }
            let central = CentralPanel::default()
                .frame(Frame::new().fill(central_fill))
                .show(ui, |ui| {
                    self.show_portal_workspace(ui, window_id, activity_now)
                });
            let mut background_open = None;
            central.response.context_menu(|ui| {
                background_open = crate::portal_theme_ui::show_appearance_menu_links(
                    ui,
                    window_id,
                    Some(self.tabs.active_id()),
                    false,
                );
            });
            if let Some(open) = background_open {
                open.apply(self);
            }
            self.show_portal_tab_drag_preview(ui);
            if status_bar == StatusBarPresentation::Floating && window_id.is_root() {
                self.show_floating_toasts(ui, activity_now);
            }
        });
    }

    fn update_cross_window_tab_drag(&mut self, ctx: &Context) {
        let active_payload = DragAndDrop::payload::<PortalTabDrag>(ctx).map(|drag| *drag);
        let primary_down = CrossWindowTabDrag::query_os_primary_button_down()
            .unwrap_or_else(|| ctx.input(|input| input.pointer.primary_down()));
        let cursor_px = CrossWindowTabDrag::query_os_cursor_px();

        if let Some(payload) = active_payload {
            let state = self.cross_window_drag.get_or_insert_with(|| {
                let source_window = payload
                    .tabs(&self.tabs)
                    .first()
                    .and_then(|id| self.tabs.tab_window(*id))
                    .unwrap_or(PortalWindowId::ROOT);
                CrossWindowTabDrag::begin(source_window, payload)
            });
            state.drag = payload;
            if let Some(cursor_px) = cursor_px {
                state.update_cursor(self.tabs.windows(), cursor_px);
            }
            if primary_down {
                // Keep every open OS viewport painting live drop previews while dragging.
                for window in self.tabs.windows() {
                    ctx.request_repaint_of(window.id.viewport_id());
                }
                return;
            }
        } else if let Some(state) = self.cross_window_drag.as_mut() {
            if let Some(cursor_px) = cursor_px {
                state.update_cursor(self.tabs.windows(), cursor_px);
            }
        } else {
            return;
        }

        // Primary button released (or drag ended): apply cross-window drop or tear-off.
        let Some(state) = self.cross_window_drag.take() else {
            return;
        };
        if let Some(target) = state.hovered_target {
            let _ = DragAndDrop::take_payload::<PortalTabDrag>(ctx);
            let moving = state.drag.tabs(&self.tabs);
            if !moving.is_empty() {
                if target.join {
                    self.tabs.move_tabs_to_pane(&moving, target.pane);
                } else {
                    self.tabs.split_tabs(&moving, target.pane, target.side);
                }
                self.sync_azure_content();
                ctx.send_viewport_cmd_to(target.window.viewport_id(), ViewportCommand::Focus);
                ctx.request_repaint();
            }
        } else if state.outside_all_windows && state.left_source_window {
            let moving = state.drag.tabs(&self.tabs);
            if self.tabs.can_tear_off(&moving) {
                let _ = DragAndDrop::take_payload::<PortalTabDrag>(ctx);
                let position = state.tear_off_position_points(self.tabs.windows());
                let size = self
                    .tabs
                    .window(state.source_window)
                    .and_then(|window| window.inner_rect.map(|rect| rect.size()))
                    .unwrap_or(PortalWindow::DEFAULT_SECONDARY_SIZE);
                if self.tabs.tear_off_tabs(&moving, position, size).is_some() {
                    self.sync_azure_content();
                    ctx.request_repaint();
                }
            }
        }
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
        let standard_heading = !target.page().is_entra()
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
        | PortalTabTarget::Notebook { .. } => true,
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
