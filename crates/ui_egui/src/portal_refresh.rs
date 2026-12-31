use crate::app::MyApp;
use crate::azure_account_picker_action::AzureAccountPickerAction;
use crate::entra_application_registration_section::EntraApplicationRegistrationSection;
use crate::entra_group_section::EntraGroupSection;
use crate::entra_user_section::EntraUserSection;
use crate::entra_user_subject::EntraUserSubject;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_helix_server_view::PortalHelixServerView;
use crate::portal_page::PortalPage;
use crate::portal_resource_output_target::PortalResourceOutputTarget;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_resource_scope::network_security_group_id;
use crate::portal_scope_view::PortalScopeView;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::resource_snapshot::load_network_security_group;
use crate::scope_activity::load_scope_activity;
use crate::scope_cost::ensure_cost_analysis_loaded;
use crate::scope_cost::load_scope_budgets;
use crate::scope_cost::load_scope_cost_alerts;
use crate::scope_cost::load_subscription_invoices;
use crate::scope_iam::load_scope_iam;
use crate::scope_tags_browser::load_scope_tags;
use crate::storage_account_browser::load_storage_account;
use crate::storage_explorer::load_storage_explorer;
use crate::storage_explorer::load_storage_explorer_container;
use crate::subscription_inventory_section::SubscriptionInventorySection;
use crate::windows::dir_window::load_local_path;
use crate::windows::management_groups_window::load_management_groups;
use crate::windows::resources_window::load_resources;
use crate::workers::load_resource_groups::load_resource_groups;
use crate::workers::load_subscriptions::load_subscriptions_with_invalidation;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_azure::ScopeImpl;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_ui_shell::shell_theme_store::ShellThemeStore;
use eframe::egui::Ui;

impl MyApp {
    pub(crate) fn can_refresh_portal_view(&self, target: &PortalTabTarget) -> bool {
        self.can_refresh_portal_view_in(target, self.tabs.active_id(), &self.azure)
    }

    pub(crate) fn can_refresh_portal_view_in(
        &self,
        target: &PortalTabTarget,
        tab: PortalTabId,
        content: &PortalAzureContent,
    ) -> bool {
        let has_azure_account = self
            .ready_azure_authentication_for(content.authentication)
            .is_some();
        match target {
            PortalTabTarget::Diagnostic { .. }
            | PortalTabTarget::TabHistory
            | PortalTabTarget::Operation { .. }
            | PortalTabTarget::Chat { .. }
            | PortalTabTarget::ChatCreate
            | PortalTabTarget::Registry(_)
            | PortalTabTarget::ModAdd
            | PortalTabTarget::ModVersion(_) => false,
            PortalTabTarget::Page(PortalPage::AgentChat | PortalPage::AgentChatModels) => {
                self.agent_chat.can_refresh_models()
            }
            PortalTabTarget::Page(PortalPage::Excalidraw)
            | PortalTabTarget::CanvasFolders
            | PortalTabTarget::Canvas { .. } => self.canvases.can_refresh(target),
            PortalTabTarget::Page(PortalPage::AgentChatTools | PortalPage::Notebooks)
            | PortalTabTarget::RuleHistory(_)
            | PortalTabTarget::AuthorizationRequest { .. }
            | PortalTabTarget::RuleActivity { .. }
            | PortalTabTarget::RuleProfile { .. }
            | PortalTabTarget::Notebook { .. } => true,
            PortalTabTarget::Page(PortalPage::HelixServers)
            | PortalTabTarget::HelixServer {
                view: PortalHelixServerView::Overview,
                ..
            } => !matches!(self.helix.servers, Loadable::Loading { .. }),
            PortalTabTarget::HelixServer { server, view } => {
                self.helix.server(server).is_some_and(|server| {
                    self.ready_helix_account(tab, &server.url)
                        .is_some_and(|account| {
                            !matches!(
                                self.helix.work(tab, &server, account, view),
                                Loadable::Loading { .. }
                            )
                        })
                })
            }
            PortalTabTarget::Page(PortalPage::Entra) => false,
            PortalTabTarget::Page(PortalPage::EntraMyUser) => {
                has_azure_account
                    && content.authentication.is_some_and(|authentication| {
                        authentication.auth_source != AzureBearerAuthSource::WorkloadIdentity
                    })
                    && content.entra_directory.can_refresh(target)
            }
            PortalTabTarget::EntraGroupSelection {
                group_ids,
                authentication,
            } => {
                has_azure_account
                    && content.authentication == Some(*authentication)
                    && !matches!(
                        content.group_reviews.get(group_ids),
                        Some(Loadable::Loading { .. })
                    )
            }
            PortalTabTarget::EntraGroupSection { group_id, section } => {
                has_azure_account
                    && match section {
                        EntraGroupSection::Overview | EntraGroupSection::Properties => content
                            .entra_directory
                            .can_refresh(&PortalTabTarget::EntraGroup(*group_id)),
                        EntraGroupSection::AzureDevOpsPermissions => !matches!(
                            content.entra_group_devops_permissions.get(group_id),
                            Some(Loadable::Loading { .. })
                        ),
                        _ => content.entra_group_data.can_refresh(*group_id, *section),
                    }
            }
            PortalTabTarget::EntraUserSection { user, section } => {
                has_azure_account
                    && (*user != EntraUserSubject::SignedIn
                        || content.authentication.is_some_and(|authentication| {
                            authentication.auth_source != AzureBearerAuthSource::WorkloadIdentity
                        }))
                    && match (section, user.user_id(&content.entra_directory)) {
                        (EntraUserSection::Overview, _) | (_, None) => {
                            content.entra_directory.can_refresh(&user.overview())
                        }
                        (EntraUserSection::DirectoryAttributes, Some(id)) => {
                            !self.egui_config.demo_mode
                                && content.entra_directory.can_refresh_user_attributes(id)
                        }
                        (EntraUserSection::GroupMemberships, Some(id)) => {
                            content.entra_user_groups.can_refresh_memberships(id)
                        }
                        (EntraUserSection::GroupOwnerships, Some(id)) => {
                            content.entra_user_groups.can_refresh_ownerships(id)
                        }
                        (EntraUserSection::ApplicationOwnership, Some(id)) => {
                            content.entra_user_applications.can_refresh_ownership(id)
                        }
                        (EntraUserSection::ApplicationAssignments, Some(id)) => {
                            content.entra_user_applications.can_refresh_assignments(id)
                        }
                        (EntraUserSection::AzureRoleAssignments, Some(id)) => {
                            content.entra_user_permissions.can_refresh_azure_roles(id)
                        }
                        (EntraUserSection::AzureDevOpsPermissions, Some(id)) => content
                            .entra_user_permissions
                            .can_refresh_devops_permissions(id),
                    }
            }
            PortalTabTarget::EntraAppRegistrationSection { id, section } => {
                has_azure_account
                    && match section {
                        EntraApplicationRegistrationSection::Overview
                        | EntraApplicationRegistrationSection::Authentication
                        | EntraApplicationRegistrationSection::CertificatesAndSecrets => content
                            .entra_directory
                            .can_refresh(&PortalTabTarget::EntraAppRegistration(*id)),
                        EntraApplicationRegistrationSection::ApiPermissions => !matches!(
                            content
                                .entra_directory
                                .app_registration_api_permissions
                                .get(id),
                            Some(Loadable::Loading { .. })
                        ),
                        EntraApplicationRegistrationSection::Owners => !matches!(
                            content.entra_directory.app_registration_owners.get(id),
                            Some(Loadable::Loading { .. })
                        ),
                        EntraApplicationRegistrationSection::AzureRoleAssignments => {
                            content.can_refresh_entra_application_azure_roles(*id)
                        }
                        EntraApplicationRegistrationSection::AzureDevOpsPermissions => !matches!(
                            content.entra_application_devops_permissions.get(id),
                            Some(Loadable::Loading { .. })
                        ),
                    }
            }
            PortalTabTarget::Page(PortalPage::Pim) => false,
            PortalTabTarget::Page(
                page @ (PortalPage::PimEntraRoles | PortalPage::PimAzureResources),
            ) => {
                has_azure_account
                    && content.authentication.is_some_and(|authentication| {
                        authentication.auth_source != AzureBearerAuthSource::WorkloadIdentity
                    })
                    && content.pim_roles.can_refresh(*page)
                    && !content
                        .pim_activation
                        .as_ref()
                        .is_some_and(|activation| activation.is_loading())
            }
            PortalTabTarget::Page(
                PortalPage::EntraUsers
                | PortalPage::EntraGroups
                | PortalPage::EntraAppRegistrations,
            )
            | PortalTabTarget::EntraUser(_)
            | PortalTabTarget::EntraGroup(_)
            | PortalTabTarget::EntraServicePrincipal(_)
            | PortalTabTarget::EntraAppRegistration(_) => {
                has_azure_account && content.entra_directory.can_refresh(target)
            }
            PortalTabTarget::Page(PortalPage::Favorites) => !self.favorites.busy(),
            PortalTabTarget::Page(
                PortalPage::Home
                | PortalPage::Resources
                | PortalPage::Subscriptions
                | PortalPage::StorageAccounts
                | PortalPage::ContainerRegistries
                | PortalPage::KeyVaults
                | PortalPage::Tags,
            )
            | PortalTabTarget::ResourcesOfType(_) => {
                has_azure_account && !matches!(content.resources, Loadable::Loading { .. })
            }
            PortalTabTarget::Resource(scope) => {
                has_azure_account && can_refresh_resource(content, scope)
            }
            PortalTabTarget::Page(PortalPage::ResourceGroups) => {
                has_azure_account && !matches!(content.resource_groups, Loadable::Loading { .. })
            }
            PortalTabTarget::Page(PortalPage::ManagementGroups) => {
                has_azure_account && !matches!(content.management_groups, Loadable::Loading { .. })
            }
            PortalTabTarget::ManagementGroup(_) => {
                has_azure_account
                    && !matches!(content.management_groups, Loadable::Loading { .. })
                    && !matches!(content.subscriptions, Loadable::Loading { .. })
            }
            PortalTabTarget::ResourceGroup(_) => {
                has_azure_account
                    && !matches!(content.resource_groups, Loadable::Loading { .. })
                    && !matches!(content.resources, Loadable::Loading { .. })
            }
            PortalTabTarget::Subscription(id) => {
                has_azure_account
                    && !matches!(content.subscriptions, Loadable::Loading { .. })
                    && match content.subscription_inventory_section(*id) {
                        SubscriptionInventorySection::Resources => {
                            !matches!(content.resources, Loadable::Loading { .. })
                        }
                        SubscriptionInventorySection::ResourceGroups => {
                            !matches!(content.resource_groups, Loadable::Loading { .. })
                        }
                    }
            }
            PortalTabTarget::ScopeView { scope, view } => {
                has_azure_account
                    && match view {
                        PortalScopeView::ActivityLog => !content
                            .scope_activity
                            .get(scope)
                            .is_some_and(|activity| activity.is_loading()),
                        PortalScopeView::AccessControl => {
                            content.scope_iam.can_refresh(&scope.arm_scope())
                        }
                        PortalScopeView::Tags => content.scope_tags.can_refresh(scope),
                        PortalScopeView::StorageExplorer => matches!(
                            scope,
                            PortalResourceScope::StorageAccount(id) if content.storage_explorer.can_refresh(id)
                        ),
                        PortalScopeView::Networking => matches!(
                            scope,
                            PortalResourceScope::StorageAccount(id) if !content.storage_account_browser.entries.get(id)
                                .is_some_and(|entry| matches!(entry.response, Loadable::Loading { .. }))
                        ),
                        PortalScopeView::CostAnalysis
                        | PortalScopeView::CostAlerts
                        | PortalScopeView::Budgets
                        | PortalScopeView::Invoices => {
                            content.scope_cost.can_refresh_view(scope, *view)
                        }
                    }
            }
            PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::Scope(scope),
                ..
            } => {
                has_azure_account
                    && match scope {
                        PortalResourceScope::ResourceGroup(_) => {
                            !matches!(content.resource_groups, Loadable::Loading { .. })
                        }
                        PortalResourceScope::Subscription(_) => {
                            !matches!(content.subscriptions, Loadable::Loading { .. })
                        }
                        PortalResourceScope::ManagementGroup(_) => {
                            !matches!(content.management_groups, Loadable::Loading { .. })
                        }
                        PortalResourceScope::Resource(scope) => {
                            can_refresh_resource(content, scope)
                        }
                        PortalResourceScope::StorageAccount(id) => !content
                            .storage_account_browser
                            .entries
                            .get(id)
                            .is_some_and(|entry| {
                                matches!(entry.response, Loadable::Loading { .. })
                            }),
                    }
            }
            PortalTabTarget::StorageAccount(id)
            | PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::StorageAccount(id),
                ..
            } => {
                has_azure_account
                    && !content
                        .storage_account_browser
                        .entries
                        .get(id)
                        .is_some_and(|entry| matches!(entry.response, Loadable::Loading { .. }))
            }
            PortalTabTarget::StorageContainer(id) => {
                has_azure_account && content.storage_explorer.can_refresh_container(id)
            }
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view:
                    PortalAzureDevOpsOrganizationView::Projects
                    | PortalAzureDevOpsOrganizationView::Project(_),
            } => self.can_refresh_azure_devops_projects_in(content, organization),
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Users,
            } => self.can_refresh_azure_devops_users_in(content, organization),
            PortalTabTarget::AzureDevOpsProject {
                organization,
                project,
                view,
            } => self.can_refresh_azure_devops_project_in(content, organization, *project, *view),
            PortalTabTarget::AzureDevOpsPipeline {
                organization,
                project,
                definition_id,
                view,
            } => self.can_refresh_azure_devops_pipeline_in(
                content,
                organization,
                *project,
                *definition_id,
                view,
            ),
            PortalTabTarget::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => self.can_refresh_azure_devops_work_item_in(content, organization, *project, *id),
            PortalTabTarget::AzureDevOpsPipelineRun(run) => {
                self.can_refresh_pipeline_run(content, run)
            }
            PortalTabTarget::Page(PortalPage::Accounts) => self.account_operation.is_none(),
            PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
            | PortalTabTarget::AzureDevOpsOrganization {
                view: PortalAzureDevOpsOrganizationView::Overview,
                ..
            } => {
                self.account_operation.is_none()
                    && !self
                        .azure_devops_organization_picker
                        .is_loading_tracked_organizations()
            }
            PortalTabTarget::Page(PortalPage::AzureTenants) | PortalTabTarget::AzureTenant(_) => {
                self.account_operation.is_none() && self.tenant_manager.can_reload_catalogue()
            }
            PortalTabTarget::LocalPath(path) => !matches!(
                self.local_path_previews.get(path),
                Some(Loadable::Loading { .. })
            ),
            PortalTabTarget::Page(PortalPage::Theme) | PortalTabTarget::ThemeResource { .. } => {
                true
            }
            PortalTabTarget::Page(
                PortalPage::StartingPoints
                | PortalPage::SelectedItems
                | PortalPage::WorkDirs
                | PortalPage::Mods
                | PortalPage::FileDrop
                | PortalPage::Logs
                | PortalPage::BackgroundWork
                | PortalPage::About
                | PortalPage::ChatTheme
                | PortalPage::DemoMode
                | PortalPage::Auditing
                | PortalPage::AzureDevOpsAudit
                | PortalPage::StorageAccountAudit
                | PortalPage::AgentChatPrompt
                | PortalPage::History
                | PortalPage::NotebookExamples
                | PortalPage::Registry
                | PortalPage::ShellCommands,
            ) => false,
        }
    }

    pub(crate) fn refresh_portal_view(&mut self, ui: &mut Ui, target: &PortalTabTarget) {
        if !self.can_refresh_portal_view(target) {
            return;
        }
        match target {
            PortalTabTarget::Page(PortalPage::AgentChat | PortalPage::AgentChatModels) => {
                self.refresh_agent_chat_models(ui.ctx())
            }
            PortalTabTarget::RuleActivity { profile, rule } => {
                crate::rule_history_view::RuleHistoryView::refresh(
                    ui,
                    self,
                    Some(profile),
                    Some(rule),
                );
            }
            PortalTabTarget::AuthorizationRequest { check, .. } => {
                crate::authorization_request_view::AuthorizationRequestView::refresh(
                    ui, self, *check,
                );
            }
            PortalTabTarget::RuleHistory(profile) => {
                crate::rule_history_view::RuleHistoryView::refresh(
                    ui,
                    self,
                    profile.as_ref(),
                    None,
                );
            }
            PortalTabTarget::Page(PortalPage::AgentChatTools)
            | PortalTabTarget::RuleProfile { .. } => {
                self.agent_chat.reload_approvals();
                self.notebooks.refresh_summaries();
            }
            PortalTabTarget::Page(PortalPage::Excalidraw)
            | PortalTabTarget::CanvasFolders
            | PortalTabTarget::Canvas { .. } => self.canvases.refresh(target),
            PortalTabTarget::Page(PortalPage::Notebooks) => self.notebooks.refresh_summaries(),
            PortalTabTarget::Notebook { .. } => self.notebooks.refresh_summaries(),
            PortalTabTarget::Diagnostic { .. }
            | PortalTabTarget::TabHistory
            | PortalTabTarget::Operation { .. }
            | PortalTabTarget::Chat { .. }
            | PortalTabTarget::ChatCreate
            | PortalTabTarget::Registry(_)
            | PortalTabTarget::ModAdd
            | PortalTabTarget::ModVersion(_) => (),
            PortalTabTarget::Page(PortalPage::HelixServers)
            | PortalTabTarget::HelixServer {
                view: PortalHelixServerView::Overview,
                ..
            } => self.refresh_helix_catalogue(),
            PortalTabTarget::HelixServer { server, view } => {
                if let Some(server) = self.helix.server(server)
                    && let Some(account) =
                        self.ready_helix_account(self.tabs.active_id(), &server.url)
                {
                    self.load_helix_work(&server, account, view, true);
                }
            }
            PortalTabTarget::Page(PortalPage::Entra) => {}
            PortalTabTarget::Page(PortalPage::EntraMyUser) => {
                self.load_entra_directory(target, true)
            }
            PortalTabTarget::EntraGroupSelection {
                group_ids,
                authentication,
            } => self.load_group_selection(group_ids, *authentication, true),
            PortalTabTarget::EntraGroupSection { group_id, section } => match section {
                EntraGroupSection::Overview | EntraGroupSection::Properties => {
                    self.load_entra_directory(&PortalTabTarget::EntraGroup(*group_id), true);
                }
                EntraGroupSection::AzureDevOpsPermissions => {
                    self.load_entra_group_devops_permissions(*group_id, true);
                }
                _ => self.load_entra_group_section(*group_id, *section, true),
            },
            PortalTabTarget::EntraUserSection { user, section } => {
                match (section, user.user_id(&self.azure.entra_directory)) {
                    (EntraUserSection::Overview, _) | (_, None) => {
                        self.load_entra_directory(&user.overview(), true);
                    }
                    (EntraUserSection::DirectoryAttributes, Some(id)) => {
                        self.load_entra_user_attributes(id, true);
                    }
                    (EntraUserSection::GroupMemberships, Some(id)) => {
                        self.load_entra_user_group_memberships(id, true);
                    }
                    (EntraUserSection::GroupOwnerships, Some(id)) => {
                        self.load_entra_user_group_ownerships(id, true);
                    }
                    (EntraUserSection::ApplicationOwnership, Some(id)) => {
                        self.load_entra_user_application_ownership(id, true);
                    }
                    (EntraUserSection::ApplicationAssignments, Some(id)) => {
                        self.load_entra_user_application_assignments(id, true);
                    }
                    (EntraUserSection::AzureRoleAssignments, Some(id)) => {
                        self.load_entra_user_azure_roles(id, true);
                    }
                    (EntraUserSection::AzureDevOpsPermissions, Some(id)) => {
                        self.load_entra_user_devops_permissions(id, true);
                    }
                }
            }
            PortalTabTarget::EntraAppRegistrationSection { id, section } => match section {
                EntraApplicationRegistrationSection::Overview
                | EntraApplicationRegistrationSection::Authentication
                | EntraApplicationRegistrationSection::CertificatesAndSecrets => {
                    self.load_entra_directory(&PortalTabTarget::EntraAppRegistration(*id), true);
                }
                EntraApplicationRegistrationSection::ApiPermissions => {
                    self.load_entra_application_api_permissions(*id, true);
                }
                EntraApplicationRegistrationSection::Owners => {
                    self.load_entra_application_owners(*id, true);
                }
                EntraApplicationRegistrationSection::AzureRoleAssignments => {
                    self.load_entra_application_azure_roles(*id, true);
                }
                EntraApplicationRegistrationSection::AzureDevOpsPermissions => {
                    self.load_entra_application_devops_permissions(*id, true);
                }
            },
            PortalTabTarget::Page(PortalPage::Pim) => {}
            PortalTabTarget::Page(
                page @ (PortalPage::PimEntraRoles | PortalPage::PimAzureResources),
            ) => {
                self.load_pim_roles(*page, true);
            }
            PortalTabTarget::Page(
                PortalPage::EntraUsers
                | PortalPage::EntraGroups
                | PortalPage::EntraAppRegistrations,
            )
            | PortalTabTarget::EntraUser(_)
            | PortalTabTarget::EntraGroup(_)
            | PortalTabTarget::EntraServicePrincipal(_)
            | PortalTabTarget::EntraAppRegistration(_) => self.load_entra_directory(target, true),
            PortalTabTarget::Page(PortalPage::Favorites) => self.favorites.reload = true,
            PortalTabTarget::Page(
                PortalPage::Home
                | PortalPage::Resources
                | PortalPage::Subscriptions
                | PortalPage::StorageAccounts
                | PortalPage::ContainerRegistries
                | PortalPage::KeyVaults
                | PortalPage::Tags,
            )
            | PortalTabTarget::ResourcesOfType(_) => load_resources(self, true),
            PortalTabTarget::Resource(scope) => refresh_resource(self, scope),
            PortalTabTarget::Page(PortalPage::ResourceGroups) => {
                load_resource_groups(self, true);
            }
            PortalTabTarget::Page(PortalPage::ManagementGroups) => {
                load_management_groups(self, true)
            }
            PortalTabTarget::ManagementGroup(_) => {
                load_management_groups(self, true);
                load_subscriptions_with_invalidation(self, true);
            }
            PortalTabTarget::ResourceGroup(_) => {
                load_resource_groups(self, true);
                load_resources(self, true);
            }
            PortalTabTarget::Subscription(id) => {
                load_subscriptions_with_invalidation(self, true);
                match self.azure.subscription_inventory_section(*id) {
                    SubscriptionInventorySection::Resources => load_resources(self, true),
                    SubscriptionInventorySection::ResourceGroups => {
                        load_resource_groups(self, true)
                    }
                }
            }
            PortalTabTarget::ScopeView { scope, view } => match view {
                PortalScopeView::ActivityLog => load_scope_activity(self, scope, true),
                PortalScopeView::AccessControl => load_scope_iam(self, &scope.arm_scope(), true),
                PortalScopeView::Tags => load_scope_tags(self, scope, true),
                PortalScopeView::StorageExplorer => {
                    if let PortalResourceScope::StorageAccount(id) = scope {
                        load_storage_explorer(self, id, true);
                    }
                }
                PortalScopeView::Networking => {
                    if let PortalResourceScope::StorageAccount(id) = scope {
                        load_storage_account(self, id, true);
                    }
                }
                PortalScopeView::CostAnalysis => ensure_cost_analysis_loaded(self, scope, true),
                PortalScopeView::CostAlerts => load_scope_cost_alerts(self, scope, true),
                PortalScopeView::Budgets => load_scope_budgets(self, scope, true),
                PortalScopeView::Invoices => {
                    if let PortalResourceScope::Subscription(id) = scope {
                        load_subscription_invoices(self, *id, true);
                    }
                }
            },
            PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::Scope(scope),
                ..
            } => match scope {
                PortalResourceScope::ResourceGroup(_) => load_resource_groups(self, true),
                PortalResourceScope::Subscription(_) => {
                    load_subscriptions_with_invalidation(self, true)
                }
                PortalResourceScope::ManagementGroup(_) => load_management_groups(self, true),
                PortalResourceScope::Resource(scope) => refresh_resource(self, scope),
                PortalResourceScope::StorageAccount(id) => load_storage_account(self, id, true),
            },
            PortalTabTarget::StorageAccount(id)
            | PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::StorageAccount(id),
                ..
            } => {
                load_storage_account(self, id, true);
            }
            PortalTabTarget::StorageContainer(id) => {
                load_storage_explorer_container(self, id, true);
            }
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view:
                    PortalAzureDevOpsOrganizationView::Projects
                    | PortalAzureDevOpsOrganizationView::Project(_),
            } => {
                self.refresh_azure_devops_projects_for(organization);
            }
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Users,
            } => self.load_azure_devops_users(organization, true),
            PortalTabTarget::AzureDevOpsProject {
                organization,
                project,
                view,
            } => {
                self.load_azure_devops_project_section(organization, *project, *view, true);
            }
            PortalTabTarget::AzureDevOpsPipeline {
                organization,
                project,
                definition_id,
                view,
            } => {
                self.load_azure_devops_pipeline(organization, *project, *definition_id, view, true)
            }
            PortalTabTarget::AzureDevOpsPipelineRun(run) => self.load_pipeline_run(run, true),
            PortalTabTarget::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => {
                let tab = self.tabs.active_id();
                let organization = organization.clone();
                let project = *project;
                let id = *id;
                self.confirm_work_item_leave([tab], move |app| {
                    if app.select_tab_for_navigation(tab) {
                        app.load_azure_devops_work_item(&organization, project, id, true);
                    }
                });
            }
            PortalTabTarget::Page(PortalPage::Accounts) => {
                if self
                    .account_picker
                    .catalogue
                    .as_ref()
                    .is_ok_and(|catalogue| self.account_manager.needs_helix_servers(catalogue))
                {
                    self.refresh_helix_catalogue();
                }
                self.handle_account_picker_action(AzureAccountPickerAction::Reload, ui.ctx());
            }
            PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations)
            | PortalTabTarget::AzureDevOpsOrganization {
                view: PortalAzureDevOpsOrganizationView::Overview,
                ..
            } => {
                self.reload_tracked_azure_devops_organizations();
                self.handle_account_picker_action(AzureAccountPickerAction::Reload, ui.ctx());
            }
            PortalTabTarget::Page(PortalPage::AzureTenants) | PortalTabTarget::AzureTenant(_) => {
                self.tenant_manager.reload_catalogue(
                    &self.work_tracker,
                    &self.executor,
                    &self.work_cache,
                    ui.ctx(),
                );
                self.handle_account_picker_action(AzureAccountPickerAction::Reload, ui.ctx());
            }
            PortalTabTarget::LocalPath(path) => load_local_path(self, path),
            PortalTabTarget::Page(PortalPage::Theme) | PortalTabTarget::ThemeResource { .. } => {
                let _ = ShellThemeStore::reload(ui.ctx());
            }
            PortalTabTarget::Page(
                PortalPage::StartingPoints
                | PortalPage::SelectedItems
                | PortalPage::WorkDirs
                | PortalPage::Mods
                | PortalPage::FileDrop
                | PortalPage::Logs
                | PortalPage::BackgroundWork
                | PortalPage::About
                | PortalPage::ChatTheme
                | PortalPage::DemoMode
                | PortalPage::Auditing
                | PortalPage::AzureDevOpsAudit
                | PortalPage::StorageAccountAudit
                | PortalPage::AgentChatPrompt
                | PortalPage::History
                | PortalPage::NotebookExamples
                | PortalPage::Registry
                | PortalPage::ShellCommands,
            ) => {}
        }
    }
}

fn can_refresh_resource(content: &PortalAzureContent, scope: &ScopeImpl) -> bool {
    if let Some(id) = network_security_group_id(scope) {
        !matches!(
            content.network_security_groups.get(id),
            Some(Loadable::Loading { .. })
        )
    } else {
        !matches!(content.resources, Loadable::Loading { .. })
    }
}

fn refresh_resource(app: &mut MyApp, scope: &ScopeImpl) {
    if let Some(id) = network_security_group_id(scope) {
        load_network_security_group(app, id, true);
    } else {
        load_resources(app, true);
    }
}
