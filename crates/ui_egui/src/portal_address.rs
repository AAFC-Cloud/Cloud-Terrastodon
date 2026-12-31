use crate::app::MyApp;
use crate::azure_devops_project_inventory::AzureDevOpsProjectInventory;
use crate::azure_devops_work_item_scope::AzureDevOpsWorkItemScope;
use crate::canvas::CanvasAddress;
use crate::entra_application_registration_section::EntraApplicationRegistrationSection;
use crate::entra_group_section::EntraGroupSection;
use crate::entra_user_section::EntraUserSection;
use crate::entra_user_subject::EntraUserSubject;
use crate::portal_address_format::PortalAddressFormat;
use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_helix_server_view::PortalHelixServerView;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_omnibox::OMNIBOX_CONTENT_HEIGHT;
use crate::portal_omnibox::PortalOmnibox;
use crate::portal_page::PortalPage;
use crate::portal_pim::PIM_PORTAL_URL;
use crate::portal_resource_output_target::PortalResourceOutputTarget;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_scope_view::PortalScopeView;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_window_id::PortalWindowId;
use crate::registry_view::RegistryView;
use crate::resource_group_list_command::resource_group_list_command;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::CostAnalysisState;
use crate::scope_cost::cost_alert_list_cli_command;
use crate::scope_cost::cost_budget_list_cli_command;
use crate::scope_cost::cost_invoice_list_cli_command;
use crate::scope_cost::cost_query_cli_command;
use crate::storage_account_show_command::storage_account_show_command;
use crate::ui_action_id::UiActionId;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::EntraApplicationClientId;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_azure::PercentEncodeExt;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure_cli::audit_cli::AzureAuditArgs;
use cloud_terrastodon_azure_cli::entra::application_registration::AzureEntraApplicationRegistrationApiPermissionsArgs;
use cloud_terrastodon_azure_cli::entra::application_registration::AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::application_registration::AzureEntraApplicationRegistrationListArgs;
use cloud_terrastodon_azure_cli::entra::application_registration::AzureEntraApplicationRegistrationOwnersArgs;
use cloud_terrastodon_azure_cli::entra::application_registration::AzureEntraApplicationRegistrationShowArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupAuditLogArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupAzureRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupListArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupSearchArgs;
use cloud_terrastodon_azure_cli::entra::group::member::AzureEntraGroupMemberListArgs;
use cloud_terrastodon_azure_cli::entra::group::owner::AzureEntraGroupOwnerListArgs;
use cloud_terrastodon_azure_cli::entra::service_principal::AzureEntraServicePrincipalApiPermissionCatalogueArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserApplicationAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserAzureRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserListArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserMeArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserOwnedApplicationsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserOwnedGroupsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserShowArgs;
use cloud_terrastodon_azure_cli::resource::AzureResourceShowArgs;
use cloud_terrastodon_azure_cli::storage::account::AzureStorageAccountAuditArgs;
use cloud_terrastodon_azure_cli::storage::blob::container::AzureStorageBlobContainerListArgs;
use cloud_terrastodon_azure_cli::storage::blob::container::AzureStorageBlobContainerShowArgs;
use cloud_terrastodon_azure_cli::tenant::AzureTenantShowArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_cli::AzureDevOpsAuditArgs;
use cloud_terrastodon_azure_devops_cli::AzureDevOpsEntraPermissionsArgs;
use cloud_terrastodon_azure_devops_cli::license_entitlement::user::AzureDevOpsLicenseEntitlementUserListArgs;
use cloud_terrastodon_azure_devops_cli::organization::AzureDevOpsOrganizationShowArgs;
use cloud_terrastodon_azure_devops_cli::project::list::AzureDevOpsProjectListArgs;
use cloud_terrastodon_azure_devops_cli::work_item::show::AzureDevOpsWorkItemShowArgs;
use cloud_terrastodon_bmc_helix::BmcHelixTicketListRequest;
use cloud_terrastodon_bmc_helix::BmcHelixWorkOrderListRequest;
use cloud_terrastodon_bmc_helix_cli::BmcHelixServerShowArgs;
use cloud_terrastodon_bmc_helix_cli::BmcHelixTicketListArgs;
use cloud_terrastodon_bmc_helix_cli::BmcHelixTicketShowArgs;
use cloud_terrastodon_bmc_helix_cli::BmcHelixWorkOrderListArgs;
use cloud_terrastodon_bmc_helix_cli::BmcHelixWorkOrderShowArgs;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_shell::SafetyHistoryArgs;
use cloud_terrastodon_shell::SafetyProfileShowArgs;
use cloud_terrastodon_shell::SafetyRuleShowArgs;
use cloud_terrastodon_shell::agent_chat::AgentChatListArgs;
use cloud_terrastodon_shell::agent_chat::AgentChatShowArgs;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::Layout;
use eframe::egui::OpenUrl;
use eframe::egui::Response;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;
use eframe::egui::containers::menu::MenuButton;
use eyre::Result;
use figue::ToArgs;
use std::borrow::Cow;
use std::sync::Arc;

/// The display address derived from a typed destination and execution identity.
pub(crate) struct PortalAddress {
    target: PortalTabTarget,
    authentication: Option<AzureBearerAuthenticationSelection>,
    devops_authentication: Option<AzureDevOpsAuthSelection>,
    account_alias: Option<CloudTerrastodonAccountAlias>,
    devops_project_name: Option<String>,
    application_client_id: Option<EntraApplicationClientId>,
    cli_command: Result<Option<String>>,
    canvas: Option<CanvasAddress>,
    identifier: Option<String>,
    azure_portal_url: Option<String>,
}

impl PortalAddress {
    fn devops_cli_command(
        target: &PortalTabTarget,
        selection: AzureDevOpsAuthSelection,
        account_alias: Option<&CloudTerrastodonAccountAlias>,
        inventory: Option<&AzureDevOpsProjectInventory>,
    ) -> Result<Option<String>> {
        let authentication = match selection {
            AzureDevOpsAuthSelection::Bearer(selection) => AzureDevOpsAuthenticationArgs {
                tenant: Some(selection.tenant_id.into()),
                account: Some(account_argument(selection.account_id, account_alias)),
                auth_source: selection.auth_source.into(),
            },
            AzureDevOpsAuthSelection::PersonalAccessToken { account_id } => {
                AzureDevOpsAuthenticationArgs {
                    tenant: None,
                    account: Some(account_argument(account_id, account_alias)),
                    auth_source: AuthSource::PersonalAccessToken,
                }
            }
        };
        if let PortalTabTarget::AzureDevOpsProject {
            organization,
            project,
            view: PortalAzureDevOpsProjectView::WorkItems,
        } = target
            && let Some(inventory) = inventory
        {
            let scope =
                inventory.work_item_scope(&(organization.as_ref().clone(), selection, *project));
            if *scope != AzureDevOpsWorkItemScope::Recent {
                return scope.cli_command(organization, *project, authentication);
            }
        }
        match target {
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Projects,
            } => format_shell_command(
                "ct az devops project list".to_owned(),
                &AzureDevOpsProjectListArgs {
                    no_cache: false,
                    organization: organization.as_ref().clone(),
                    authentication,
                },
            )
            .map(Some),
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Users,
            } if organization.organization_name().is_ok() => format_shell_command(
                "ct az devops license-entitlement user list".to_owned(),
                &AzureDevOpsLicenseEntitlementUserListArgs {
                    no_cache: false,
                    organization: organization.as_ref().clone(),
                    authentication,
                },
            )
            .map(Some),
            PortalTabTarget::AzureDevOpsProject {
                organization,
                project,
                view,
            } => view.cli_command(organization, *project, authentication),
            PortalTabTarget::AzureDevOpsPipeline {
                organization,
                project,
                definition_id,
                view,
            } => view.cli_command(organization, *project, *definition_id, authentication),
            PortalTabTarget::AzureDevOpsPipelineRun(run) => {
                run.cli_command(authentication).map(Some)
            }
            PortalTabTarget::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => format_shell_command(
                "ct az devops work-item show".to_owned(),
                &AzureDevOpsWorkItemShowArgs {
                    organization: organization.as_ref().clone(),
                    project: (*project).into(),
                    authentication,
                    id: *id,
                    expand: AzureDevOpsWorkItemExpand::All,
                    fields: None,
                    as_of: None,
                    no_cache: false,
                },
            )
            .map(Some),
            _ => Ok(None),
        }
    }

    fn cli_command(
        target: &PortalTabTarget,
        authentication: Option<AzureBearerAuthenticationSelection>,
        account_alias: Option<&CloudTerrastodonAccountAlias>,
    ) -> Result<Option<String>> {
        match target {
            PortalTabTarget::Page(PortalPage::Registry) => {
                return RegistryView::Types.command().map(Some);
            }
            PortalTabTarget::Registry(view) => return view.command().map(Some),
            PortalTabTarget::ModAdd => return Ok(Some("ct mod add --help".into())),
            PortalTabTarget::ModVersion(key) => return Ok(Some(format!("ct mod inspect {key}"))),
            PortalTabTarget::Operation { address, .. } => return Ok(Some(address.to_string())),
            PortalTabTarget::Page(PortalPage::Mods) => return Ok(Some("ct mod list".into())),
            PortalTabTarget::Page(PortalPage::AgentChat) => {
                return format_shell_command("ct agent chat list".into(), &AgentChatListArgs {})
                    .map(Some);
            }
            PortalTabTarget::Chat { id, .. } => {
                return format_shell_command(
                    "ct agent chat show".into(),
                    &AgentChatShowArgs {
                        chat_id: *id,
                        revision: None,
                    },
                )
                .map(Some);
            }
            PortalTabTarget::Page(PortalPage::Excalidraw) => {
                return Ok(Some("ct excalidraw list".into()));
            }
            PortalTabTarget::CanvasFolders => return Ok(Some("ct excalidraw folders".into())),
            PortalTabTarget::Canvas { id, view } => {
                let verb = match view {
                    crate::canvas::CanvasView::Editor | crate::canvas::CanvasView::Export => "show",
                    crate::canvas::CanvasView::History => "history",
                };
                return Ok(Some(format!("ct excalidraw {verb} {id}")));
            }
            PortalTabTarget::Page(PortalPage::Notebooks) => {
                return Ok(Some("ct notebook list".into()));
            }
            PortalTabTarget::Notebook { id, .. } => {
                return Ok(Some(format!("ct notebook show {id}")));
            }
            PortalTabTarget::Page(PortalPage::ShellCommands) => {
                return Ok(Some("ct shell \"help list --short\"".into()));
            }
            PortalTabTarget::Page(PortalPage::AgentChatModels) => {
                return Ok(Some("ct ollama model list".into()));
            }
            PortalTabTarget::Page(PortalPage::AgentChatTools) => {
                return Ok(Some("ct safety profile list".into()));
            }
            PortalTabTarget::Page(PortalPage::Theme | PortalPage::ChatTheme)
            | PortalTabTarget::ThemeResource { .. } => {
                return Ok(Some("ct ui show".into()));
            }
            PortalTabTarget::Diagnostic { .. } | PortalTabTarget::TabHistory => return Ok(None),
            PortalTabTarget::AuthorizationRequest { check, .. } => {
                return format_shell_command(
                    "ct safety history".into(),
                    &SafetyHistoryArgs {
                        check: Some(*check),
                        ..Default::default()
                    },
                )
                .map(Some);
            }
            PortalTabTarget::RuleActivity { profile, rule } => {
                return format_shell_command(
                    "ct safety history".into(),
                    &SafetyHistoryArgs {
                        profile: Some(profile.clone()),
                        rule: Some(rule.clone()),
                        ..Default::default()
                    },
                )
                .map(Some);
            }
            PortalTabTarget::RuleHistory(profile) => {
                return format_shell_command(
                    "ct safety history".into(),
                    &SafetyHistoryArgs {
                        profile: profile.clone(),
                        ..Default::default()
                    },
                )
                .map(Some);
            }
            PortalTabTarget::RuleProfile { profile, rule } => {
                let command = match rule {
                    Some(id) => SafetyRuleShowArgs {
                        id: id.clone(),
                        profile: Some(profile.clone()),
                    }
                    .command(),
                    None => SafetyProfileShowArgs {
                        id: profile.clone(),
                    }
                    .command(),
                };
                return Ok(Some(format!("ct {command}")));
            }
            PortalTabTarget::Page(PortalPage::AgentChatPrompt) => {
                return Ok(Some("ct agent prompt show".into()));
            }
            PortalTabTarget::Page(PortalPage::AzureTenants) => {
                return Ok(Some("ct az tenant list".into()));
            }
            PortalTabTarget::Page(PortalPage::AzureDevOpsOrganizations) => {
                return Ok(Some("ct az devops org list".into()));
            }
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Overview,
            } => {
                return Ok(Some(format_cli_command(
                    "devops org show",
                    &AzureDevOpsOrganizationShowArgs {
                        organization: Some(organization.as_ref().clone()),
                        require_tenant: false,
                    },
                )?));
            }
            PortalTabTarget::AzureTenant(tenant) => {
                let authentication = authentication
                    .filter(|selection| selection.tenant_id == *tenant)
                    .map(|selection| authentication_args(selection, account_alias))
                    .unwrap_or_else(|| AzureAuthenticationArgs {
                        tenant: Some((*tenant).into()),
                        ..Default::default()
                    });
                return Ok(Some(format_cli_command(
                    "tenant show",
                    &AzureTenantShowArgs { authentication },
                )?));
            }
            _ => {}
        }
        let Some(selection) = authentication else {
            return Ok(None);
        };
        let authentication = authentication_args(selection, account_alias);
        let command = match target {
            PortalTabTarget::Page(PortalPage::ResourceGroups) => {
                resource_group_list_command(authentication)?
            }
            PortalTabTarget::Page(PortalPage::Auditing) => format_cli_command(
                "audit",
                &AzureAuditArgs {
                    authentication,
                    clean: false,
                },
            )?,
            PortalTabTarget::Page(PortalPage::StorageAccountAudit) => format_cli_command(
                "storage account audit",
                &AzureStorageAccountAuditArgs {
                    authentication,
                    clean: false,
                },
            )?,
            PortalTabTarget::Page(
                page @ (PortalPage::Resources
                | PortalPage::Subscriptions
                | PortalPage::StorageAccounts),
            ) => {
                let operation = match page {
                    PortalPage::Resources => "resource list",
                    PortalPage::Subscriptions => "subscription list",
                    _ => "storage account list",
                };
                format_cli_command(operation, &authentication)?
            }
            PortalTabTarget::Page(PortalPage::EntraUsers) => format_cli_command(
                "entra user list",
                &AzureEntraUserListArgs {
                    authentication,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::Page(PortalPage::EntraGroups) => format_cli_command(
                "entra group list",
                &AzureEntraGroupListArgs {
                    authentication,
                    for_member: None,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::Page(PortalPage::EntraAppRegistrations) => format_cli_command(
                "entra application-registration list",
                &AzureEntraApplicationRegistrationListArgs {
                    authentication,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraServicePrincipal(id) => format_cli_command(
                "entra service-principal api-permission-catalogue",
                &AzureEntraServicePrincipalApiPermissionCatalogueArgs {
                    authentication,
                    service_principal_id: *id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::Page(PortalPage::EntraMyUser)
            | PortalTabTarget::EntraUserSection {
                user: EntraUserSubject::SignedIn,
                section: EntraUserSection::Overview,
            } => format_cli_command(
                "entra user me",
                &AzureEntraUserMeArgs {
                    authentication,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraUser(id) => format_cli_command(
                "entra user show",
                &AzureEntraUserShowArgs {
                    authentication,
                    user: (*id).into(),
                    deep: false,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraUserSection {
                user: EntraUserSubject::Directory(id),
                section,
            } => entra_user_section_command(authentication, *id, *section)?,
            PortalTabTarget::EntraGroup(id)
            | PortalTabTarget::EntraGroupSection {
                group_id: id,
                section: EntraGroupSection::Overview | EntraGroupSection::Properties,
            } => format_cli_command(
                "entra group search",
                &AzureEntraGroupSearchArgs {
                    authentication,
                    search_term: id.to_string(),
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraGroupSection {
                group_id,
                section: EntraGroupSection::Owners,
            } => format_cli_command(
                "entra group owner list",
                &AzureEntraGroupOwnerListArgs {
                    authentication,
                    group_id: *group_id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraGroupSection {
                group_id,
                section: EntraGroupSection::RoleAssignments,
            } => format_cli_command(
                "entra group role-assignments",
                &AzureEntraGroupRoleAssignmentsArgs {
                    authentication,
                    group_id: *group_id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraGroupSection {
                group_id,
                section: EntraGroupSection::AzureRoleAssignments,
            } => format_cli_command(
                "entra group azure-role-assignments",
                &AzureEntraGroupAzureRoleAssignmentsArgs {
                    authentication,
                    group_id: *group_id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraGroupSection {
                group_id,
                section: EntraGroupSection::AuditLog,
            } => format_cli_command(
                "entra group audit-log",
                &AzureEntraGroupAuditLogArgs {
                    authentication,
                    group_id: *group_id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraGroupSection {
                group_id,
                section: EntraGroupSection::Members,
            } => format_cli_command(
                "entra group member list",
                &AzureEntraGroupMemberListArgs {
                    authentication,
                    group_id: *group_id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraGroupSection {
                group_id,
                section: EntraGroupSection::AzureDevOpsPermissions,
            } => format_cli_command(
                "devops entra-permissions",
                &AzureDevOpsEntraPermissionsArgs {
                    user: None,
                    group: Some(*group_id),
                    application: None,
                    organization: Vec::new(),
                    authentication: AzureAuthenticationArgs {
                        tenant: authentication.tenant,
                        ..Default::default()
                    },
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraAppRegistration(id)
            | PortalTabTarget::EntraAppRegistrationSection {
                id,
                section:
                    EntraApplicationRegistrationSection::Overview
                    | EntraApplicationRegistrationSection::Authentication
                    | EntraApplicationRegistrationSection::CertificatesAndSecrets,
            } => format_cli_command(
                "entra application-registration show",
                &AzureEntraApplicationRegistrationShowArgs {
                    authentication,
                    application_registration: id.to_string(),
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraAppRegistrationSection {
                id,
                section: EntraApplicationRegistrationSection::ApiPermissions,
            } => format_cli_command(
                "entra application-registration api-permissions",
                &AzureEntraApplicationRegistrationApiPermissionsArgs {
                    authentication,
                    application_object_id: *id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraAppRegistrationSection {
                id,
                section: EntraApplicationRegistrationSection::Owners,
            } => format_cli_command(
                "entra application-registration owners",
                &AzureEntraApplicationRegistrationOwnersArgs {
                    authentication,
                    application_object_id: *id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraAppRegistrationSection {
                id,
                section: EntraApplicationRegistrationSection::AzureRoleAssignments,
            } => format_cli_command(
                "entra application-registration azure-role-assignments",
                &AzureEntraApplicationRegistrationAzureRoleAssignmentsArgs {
                    authentication,
                    application_object_id: *id,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::EntraAppRegistrationSection {
                id,
                section: EntraApplicationRegistrationSection::AzureDevOpsPermissions,
            } => format_cli_command(
                "devops entra-permissions",
                &AzureDevOpsEntraPermissionsArgs {
                    user: None,
                    group: None,
                    application: Some(*id),
                    organization: Vec::new(),
                    authentication,
                    no_cache: false,
                },
            )?,
            PortalTabTarget::ScopeView {
                scope: PortalResourceScope::StorageAccount(id),
                view: PortalScopeView::StorageExplorer,
            } => format_cli_command(
                "storage blob container list",
                &AzureStorageBlobContainerListArgs {
                    authentication,
                    storage_account: id.clone(),
                    no_cache: false,
                },
            )?,
            PortalTabTarget::StorageAccount(id)
            | PortalTabTarget::ScopeView {
                scope: PortalResourceScope::StorageAccount(id),
                view: PortalScopeView::Networking,
            } => storage_account_show_command(authentication, id, false, None)?,
            PortalTabTarget::ScopeView {
                scope,
                view: PortalScopeView::CostAnalysis,
            } => {
                return cost_query_cli_command(
                    scope,
                    &CostAnalysisState::default(),
                    Some(selection),
                    account_alias,
                );
            }
            PortalTabTarget::ScopeView {
                scope,
                view: PortalScopeView::Budgets,
            } => {
                return cost_budget_list_cli_command(scope, Some(selection), account_alias);
            }
            PortalTabTarget::ScopeView {
                scope,
                view: PortalScopeView::CostAlerts,
            } => {
                return cost_alert_list_cli_command(scope, Some(selection), account_alias);
            }
            PortalTabTarget::ScopeView {
                scope,
                view: PortalScopeView::Invoices,
            } => {
                return cost_invoice_list_cli_command(scope, Some(selection), account_alias);
            }
            PortalTabTarget::StorageContainer(id) => format_shell_command(
                "ct az storage blob container show".to_owned(),
                &AzureStorageBlobContainerShowArgs {
                    authentication,
                    storage_account: id.storage_account_id.clone(),
                    container: id.container_name.clone(),
                    no_cache: false,
                },
            )?,
            PortalTabTarget::Resource(id) => {
                resource_show_command(authentication, id.expanded_form(), None)?
            }
            PortalTabTarget::ResourceOutput { resource, format } => match resource {
                PortalResourceOutputTarget::StorageAccount(id) => {
                    storage_account_show_command(authentication, id, false, Some(*format))?
                }
                PortalResourceOutputTarget::Scope(PortalResourceScope::Resource(id)) => {
                    resource_show_command(authentication, id.expanded_form(), Some(*format))?
                }
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        Ok(Some(command))
    }

    fn identifier(target: &PortalTabTarget) -> Option<String> {
        Some(match target {
            PortalTabTarget::Canvas { id, .. } => id.to_string(),
            PortalTabTarget::CanvasFolders => return None,
            PortalTabTarget::ManagementGroup(id) => id.expanded_form(),
            PortalTabTarget::Subscription(id) => id.expanded_form(),
            PortalTabTarget::ResourceGroup(id) => id.expanded_form(),
            PortalTabTarget::StorageAccount(id) => id.expanded_form(),
            PortalTabTarget::StorageContainer(id) => id.to_string(),
            PortalTabTarget::Resource(id) => id.expanded_form(),
            PortalTabTarget::ResourceOutput { resource, .. } => resource.resource_id(),
            PortalTabTarget::ScopeView { scope, .. } => scope.arm_scope().expanded_form(),
            PortalTabTarget::EntraUser(id)
            | PortalTabTarget::EntraUserSection {
                user: EntraUserSubject::Directory(id),
                ..
            } => id.to_string(),
            PortalTabTarget::EntraUserSection {
                user: EntraUserSubject::SignedIn,
                ..
            } => return None,
            PortalTabTarget::EntraGroup(id) => id.to_string(),
            PortalTabTarget::EntraGroupSection { group_id, .. } => group_id.to_string(),
            PortalTabTarget::EntraServicePrincipal(id) => id.to_string(),
            PortalTabTarget::EntraAppRegistration(id)
            | PortalTabTarget::EntraAppRegistrationSection { id, .. } => id.to_string(),
            PortalTabTarget::AzureTenant(id) => id.to_string(),
            PortalTabTarget::ThemeResource { theme_id, .. } => theme_id.as_str().to_owned(),
            PortalTabTarget::ResourcesOfType(kind) => kind.to_string(),
            PortalTabTarget::LocalPath(path) => path.display().to_string(),
            PortalTabTarget::AzureDevOpsOrganization { organization, view } => match view {
                PortalAzureDevOpsOrganizationView::Project(id) => id.to_string(),
                _ => organization.expanded_form(),
            },
            PortalTabTarget::AzureDevOpsProject { project, .. } => project.to_string(),
            PortalTabTarget::AzureDevOpsPipeline { definition_id, .. } => definition_id.to_string(),
            PortalTabTarget::AzureDevOpsPipelineRun(run) => run.build_id.to_string(),
            PortalTabTarget::AzureDevOpsWorkItem { id, .. } => id.to_string(),
            PortalTabTarget::HelixServer { server, view } => match view {
                PortalHelixServerView::WorkOrder(id) => id.to_string(),
                PortalHelixServerView::Ticket(id)
                | PortalHelixServerView::FilteredTicket { id, .. } => id.to_string(),
                _ => server.to_string(),
            },
            PortalTabTarget::AuthorizationRequest { check, .. } => check.to_string(),
            PortalTabTarget::RuleActivity { rule, .. } => rule.to_string(),
            PortalTabTarget::Diagnostic { .. } | PortalTabTarget::TabHistory => return None,
            PortalTabTarget::RuleHistory(profile) => profile.as_ref()?.to_string(),
            PortalTabTarget::RuleProfile { profile, rule } => rule
                .as_ref()
                .map_or_else(|| profile.to_string(), ToString::to_string),
            PortalTabTarget::Notebook { id, .. } => id.to_string(),
            PortalTabTarget::Chat { id, .. } => id.to_string(),
            PortalTabTarget::Registry(RegistryView::Definition(shape)) => shape.qualified_name(),
            PortalTabTarget::Registry(_)
            | PortalTabTarget::ChatCreate
            | PortalTabTarget::ModAdd => return None,
            PortalTabTarget::ModVersion(key) => key.clone(),
            PortalTabTarget::Operation { owner, .. } => owner.clone(),
            PortalTabTarget::Page(_) => return None,
        })
    }

    fn azure_portal_url(
        target: &PortalTabTarget,
        tenant_id: Option<AzureTenantId>,
        application_client_id: Option<EntraApplicationClientId>,
    ) -> Option<String> {
        let id = match target {
            // Microsoft documents this shortcut for opening My roles directly.
            // https://learn.microsoft.com/en-us/entra/id-governance/privileged-identity-management/groups-activate-roles#activate-a-role
            PortalTabTarget::Page(page) if page.is_pim_section() => {
                return Some(PIM_PORTAL_URL.into());
            }
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Overview,
            } => return Some(organization.expanded_form()),
            PortalTabTarget::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Users,
            } if organization.organization_name().is_ok() => {
                return organization
                    .api_url("dev.azure.com", "_settings/users", &[])
                    .ok()
                    .map(|url| url.to_string());
            }
            PortalTabTarget::Page(PortalPage::Subscriptions) => {
                return Some(
                    "https://portal.azure.com/#view/Microsoft_Azure_Billing/SubscriptionsBladeV2"
                        .into(),
                );
            }
            PortalTabTarget::AzureDevOpsPipeline {
                organization,
                project,
                definition_id,
                ..
            } => {
                return Some(PortalAzureDevOpsPipelineView::portal_url(
                    organization,
                    *project,
                    *definition_id,
                ));
            }
            PortalTabTarget::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => {
                // Azure DevOps accepts the project ID in place of its name in web links.
                // https://learn.microsoft.com/azure/devops/organizations/projects/rename-project
                return Some(format!(
                    "{}/{project}/_workitems/edit/{id}",
                    organization.expanded_form().trim_end_matches('/')
                ));
            }
            PortalTabTarget::AzureDevOpsPipelineRun(run) => return Some(run.portal_url()),
            PortalTabTarget::Page(PortalPage::EntraAppRegistrations) => {
                let tenant_prefix = tenant_id.map_or_else(String::new, |id| format!("@{id}/"));
                return Some(format!(
                    "https://portal.azure.com/#{tenant_prefix}view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade"
                ));
            }
            PortalTabTarget::EntraAppRegistration(_) => {
                return Some(Self::app_registration_portal_url(
                    EntraApplicationRegistrationSection::Overview,
                    tenant_id?,
                    application_client_id?,
                ));
            }
            PortalTabTarget::EntraAppRegistrationSection { section, .. } => {
                return Some(Self::app_registration_portal_url(
                    *section,
                    tenant_id?,
                    application_client_id?,
                ));
            }
            PortalTabTarget::EntraServicePrincipal(id) => {
                let tenant_id = tenant_id?;
                let client_id = application_client_id?;
                // https://learn.microsoft.com/en-ie/answers/questions/5837481/enterprise-application-display-name-is-not-matchin
                return Some(format!(
                    "https://portal.azure.com/#@{tenant_id}/view/Microsoft_AAD_IAM/ManagedAppMenuBlade/~/Overview/objectId/{id}/appId/{client_id}"
                ));
            }
            PortalTabTarget::Subscription(id) => id.expanded_form(),
            PortalTabTarget::ResourceGroup(id) => id.expanded_form(),
            PortalTabTarget::ScopeView { scope, .. } => scope.arm_scope().expanded_form(),
            PortalTabTarget::StorageAccount(id) => id.expanded_form(),
            PortalTabTarget::StorageContainer(id) => id.storage_account_id.expanded_form(),
            PortalTabTarget::Resource(id) => id.expanded_form(),
            PortalTabTarget::ResourceOutput { resource, .. } => resource.resource_id(),
            _ => return None,
        };
        let tenant_id = tenant_id?;
        // Escape the ARM ID's components while keeping the portal fragment's separators.
        let path = id
            .split('/')
            .map(PercentEncodeExt::percent_encode)
            .collect::<Vec<_>>()
            .join("/");
        let blade = match target {
            PortalTabTarget::ScopeView {
                view: PortalScopeView::CostAnalysis,
                ..
            } => "costAnalysis",
            PortalTabTarget::ScopeView {
                view: PortalScopeView::CostAlerts,
                ..
            } => "costAlerts",
            PortalTabTarget::ScopeView {
                view: PortalScopeView::Budgets,
                ..
            } => "budgets",
            PortalTabTarget::ScopeView {
                view: PortalScopeView::Invoices,
                ..
            } => "invoices",
            _ => "overview",
        };
        Some(format!(
            "https://portal.azure.com/#@{tenant_id}/resource{path}/{blade}"
        ))
    }

    fn app_registration_portal_url(
        section: EntraApplicationRegistrationSection,
        tenant_id: AzureTenantId,
        client_id: EntraApplicationClientId,
    ) -> String {
        let blade = match section {
            EntraApplicationRegistrationSection::ApiPermissions => "CallAnAPI",
            EntraApplicationRegistrationSection::Authentication => "Authentication",
            EntraApplicationRegistrationSection::CertificatesAndSecrets => "Credentials",
            EntraApplicationRegistrationSection::Owners => "Owners",
            // The role and permission scans span scopes or organizations.
            EntraApplicationRegistrationSection::Overview
            | EntraApplicationRegistrationSection::AzureRoleAssignments
            | EntraApplicationRegistrationSection::AzureDevOpsPermissions => "Overview",
        };
        // The portal's appId parameter is the application (client) ID.
        // https://source.dot.net/Aspire.Hosting.Azure.EntraId/EntraIdUrls.cs.html
        format!(
            "https://portal.azure.com/#@{tenant_id}/view/Microsoft_AAD_RegisteredApps/ApplicationMenuBlade/~/{blade}/appId/{client_id}/isMSAApp~/false"
        )
    }

    fn value(&self, format: PortalAddressFormat) -> Option<&str> {
        match format {
            PortalAddressFormat::PortalUrl => self.azure_portal_url.as_deref(),
            PortalAddressFormat::Cli => self.cli_command.as_ref().ok()?.as_deref(),
            PortalAddressFormat::Id => self.identifier.as_deref(),
        }
    }

    fn default_format(&self) -> Option<PortalAddressFormat> {
        let order = if matches!(
            self.target,
            PortalTabTarget::ResourceOutput { .. }
                | PortalTabTarget::ScopeView { .. }
                | PortalTabTarget::StorageContainer(_)
                | PortalTabTarget::AzureDevOpsPipeline {
                    view: PortalAzureDevOpsPipelineView::Security
                        | PortalAzureDevOpsPipelineView::Settings
                        | PortalAzureDevOpsPipelineView::Yaml(_)
                        | PortalAzureDevOpsPipelineView::Variables,
                    ..
                }
                | PortalTabTarget::EntraAppRegistrationSection {
                    section: EntraApplicationRegistrationSection::AzureRoleAssignments
                        | EntraApplicationRegistrationSection::AzureDevOpsPermissions,
                    ..
                }
        ) {
            [
                PortalAddressFormat::Cli,
                PortalAddressFormat::Id,
                PortalAddressFormat::PortalUrl,
            ]
        } else {
            PortalAddressFormat::ALL
        };
        order
            .into_iter()
            .find(|&format| self.value(format).is_some())
    }

    #[cfg(test)]
    fn show(&self, ui: &mut Ui, search: &str, omnibox: &mut PortalOmnibox) -> bool {
        self.show_in_scope(ui, search, omnibox, PortalWindowId(0), None, None)
    }

    fn show_in_scope(
        &self,
        ui: &mut Ui,
        search: &str,
        omnibox: &mut PortalOmnibox,
        window_id: PortalWindowId,
        tab_id: Option<PortalTabId>,
        navigation: Option<&PortalNavigationPreferences>,
    ) -> bool {
        let appearance = UiAppearancePreferences::load(ui.ctx());
        let format_id = ui.make_persistent_id("portal-address-format");
        let selected = ui.data(|data| data.get_temp::<PortalAddressFormat>(format_id));
        let mut format = selected
            .filter(|&format| self.value(format).is_some())
            .or_else(|| self.default_format());
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        let height = OMNIBOX_CONTENT_HEIGHT + 2.0 * border.width;
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let hovered = ui.rect_contains_pointer(rect);
        let show_open_in_browser = appearance
            .effective_visibility(
                UiActionId::ToolbarOpenInBrowser,
                window_id,
                tab_id,
                navigation,
            )
            .is_inline(hovered);
        let show_address_format = appearance
            .effective_visibility(
                UiActionId::ToolbarAddressFormat,
                window_id,
                tab_id,
                navigation,
            )
            .is_inline(hovered);
        let radius = (rect.height() * 0.5).round() as u8;
        ui.painter()
            .rect_filled(rect, radius, ui.visuals().faint_bg_color);

        let mut content = ui.new_child(
            UiBuilder::new()
                .id_salt("portal-address-content")
                .max_rect(rect.shrink(border.width))
                .layout(Layout::right_to_left(Align::Center)),
        );
        content.shrink_clip_rect(rect);
        content.spacing_mut().item_spacing.x = 0.0;
        content.spacing_mut().interact_size.y = OMNIBOX_CONTENT_HEIGHT;
        content.add_space(6.0);
        if show_open_in_browser
            && content.available_width() >= 100.0
            && let Some(url) = &self.azure_portal_url
        {
            open_in_browser(&mut content, url);
            content.add_space(4.0);
        }

        let mut leading_segment = None;
        let changed = content
            .with_layout(Layout::left_to_right(Align::Center), |ui| {
                if show_address_format
                    && ui.available_width() >= 84.0
                    && let Some(current) = format
                {
                    let background = ui.painter().add(Shape::Noop);
                    let (choice, picker) = self.show_format_picker(ui, current);
                    let fill = ui.style().interact(&picker).weak_bg_fill;
                    leading_segment = Some((background, picker.rect.right(), fill));
                    if choice != current {
                        format = Some(choice);
                        ui.data_mut(|data| data.insert_temp(format_id, choice));
                    }
                }
                ui.add_space(6.0);
                if let Some(tab) = tab_id
                    && let Some(format) = format
                {
                    ui.data_mut(|data| {
                        data.insert_temp(eframe::egui::Id::new(("address-for-tab", tab)), format)
                    });
                }
                let title = self.target.title();
                let address = format
                    .and_then(|format| self.value(format))
                    .unwrap_or(&title);
                let error_tooltip = self
                    .cli_command
                    .as_ref()
                    .err()
                    .map(|error| format!("{address}\nCould not format CLI command · {error}"));
                omnibox.show(
                    ui,
                    address,
                    error_tooltip.as_deref().unwrap_or(address),
                    matches!(
                        format,
                        Some(PortalAddressFormat::Cli | PortalAddressFormat::Id)
                    ),
                    search,
                )
            })
            .inner;
        if let Some((background, divider, fill)) = leading_segment {
            // Paint the same rounded shape as the bar, clipped at the join.
            let mut segment = rect;
            segment.set_right(divider);
            ui.painter()
                .with_clip_rect(segment)
                .set(background, Shape::rect_filled(rect, radius, fill));
            ui.painter().vline(divider, rect.y_range(), border);
        }
        ui.painter()
            .rect_stroke(rect, radius, border, StrokeKind::Inside);
        changed
    }

    fn show_format_picker(
        &self,
        ui: &mut Ui,
        current: PortalAddressFormat,
    ) -> (PortalAddressFormat, Response) {
        let menu_style = Arc::clone(ui.style());
        let mut format = current;
        let picker = ui
            .scope(|ui| {
                let compact = ui.available_width() < 175.0;
                ui.spacing_mut().button_padding.x = if compact { 6.0 } else { 10.0 };
                let widgets = &mut ui.visuals_mut().widgets;
                for visuals in [
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                    &mut widgets.open,
                ] {
                    visuals.expansion = 0.0;
                    visuals.bg_stroke = Stroke::NONE;
                }
                let button = if compact {
                    Button::new(RichText::new("▼").size(9.0))
                        .min_size(Vec2::splat(OMNIBOX_CONTENT_HEIGHT))
                } else {
                    Button::new(current.label())
                        .right_text(RichText::new("▼").size(8.0))
                        .min_size(Vec2::new(86.0, OMNIBOX_CONTENT_HEIGHT))
                }
                .fill(Color32::TRANSPARENT);
                MenuButton::from_button(button)
                    .ui(ui, |ui| {
                        ui.set_style(menu_style);
                        for choice in PortalAddressFormat::ALL {
                            if self.value(choice).is_some()
                                && ui
                                    .selectable_label(current == choice, choice.label())
                                    .clicked()
                            {
                                format = choice;
                                ui.close();
                            }
                        }
                        if let Some(value) = self.value(current) {
                            ui.separator();
                            if ui.button(format!("Copy {}", current.label())).clicked() {
                                ui.ctx().copy_text(value.to_owned());
                                ui.close();
                            }
                        }
                    })
                    .0
                    .tooltip_above("Address format")
            })
            .inner;
        (format, picker)
    }
}

fn open_in_browser(ui: &mut Ui, url: &str) {
    let label = "Open in browser";
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(OMNIBOX_CONTENT_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), label));
    let painter = ui.painter();
    let visuals = ui.style().interact(&response);
    let center = rect.center();
    if response.hovered() || response.is_pointer_button_down_on() {
        painter.circle_filled(center, 12.0, visuals.weak_bg_fill);
    }
    if response.has_focus() {
        painter.circle_stroke(center, 12.0, visuals.fg_stroke);
    }
    let stroke = Stroke::new(1.4, visuals.fg_stroke.color);
    let point = |x, y| center + Vec2::new(x, y);
    painter.add(Shape::line(
        vec![
            point(0.0, -5.0),
            point(-5.5, -5.0),
            point(-5.5, 5.5),
            point(5.0, 5.5),
            point(5.0, 0.0),
        ],
        stroke,
    ));
    painter.line_segment([point(-0.5, 0.5), point(6.5, -6.5)], stroke);
    painter.add(Shape::line(
        vec![point(2.0, -6.5), point(6.5, -6.5), point(6.5, -2.0)],
        stroke,
    ));
    if response
        .on_hover_cursor(CursorIcon::PointingHand)
        .tooltip_above(label)
        .clicked()
    {
        ui.ctx().open_url(OpenUrl::new_tab(url));
    }
}

fn account_argument(
    account_id: CloudTerrastodonAccountId,
    alias: Option<&CloudTerrastodonAccountAlias>,
) -> CloudTerrastodonAccountArgument {
    alias.cloned().map_or(
        CloudTerrastodonAccountArgument::Id(account_id),
        CloudTerrastodonAccountArgument::Alias,
    )
}

fn authentication_args(
    selection: AzureBearerAuthenticationSelection,
    account_alias: Option<&CloudTerrastodonAccountAlias>,
) -> AzureAuthenticationArgs {
    AzureAuthenticationArgs {
        tenant: Some(selection.tenant_id.into()),
        account: Some(account_argument(selection.account_id, account_alias)),
        auth_source: selection.auth_source.into(),
    }
}

fn format_cli_command(operation: &str, args: &impl ToArgs) -> Result<String> {
    format_shell_command(format!("ct az {operation}"), args)
}

fn entra_user_section_command(
    authentication: AzureAuthenticationArgs,
    user_id: EntraUserId,
    section: EntraUserSection,
) -> Result<String> {
    match section {
        EntraUserSection::Overview | EntraUserSection::DirectoryAttributes => format_cli_command(
            "entra user show",
            &AzureEntraUserShowArgs {
                authentication,
                user: user_id.into(),
                deep: section == EntraUserSection::DirectoryAttributes,
                no_cache: false,
            },
        ),
        EntraUserSection::GroupMemberships => format_cli_command(
            "entra group list",
            &AzureEntraGroupListArgs {
                authentication,
                for_member: Some(user_id.into()),
                no_cache: false,
            },
        ),
        EntraUserSection::GroupOwnerships => format_cli_command(
            "entra user owned-groups",
            &AzureEntraUserOwnedGroupsArgs {
                authentication,
                user_id,
                no_cache: false,
            },
        ),
        EntraUserSection::ApplicationOwnership => format_cli_command(
            "entra user owned-applications",
            &AzureEntraUserOwnedApplicationsArgs {
                authentication,
                user_id,
                no_cache: false,
            },
        ),
        EntraUserSection::ApplicationAssignments => format_cli_command(
            "entra user application-assignments",
            &AzureEntraUserApplicationAssignmentsArgs {
                authentication,
                user_id,
                no_cache: false,
            },
        ),
        EntraUserSection::AzureRoleAssignments => format_cli_command(
            "entra user azure-role-assignments",
            &AzureEntraUserAzureRoleAssignmentsArgs {
                authentication,
                user_id,
                no_cache: false,
            },
        ),
        EntraUserSection::AzureDevOpsPermissions => format_cli_command(
            "devops entra-permissions",
            &AzureDevOpsEntraPermissionsArgs {
                user: Some(user_id),
                group: None,
                application: None,
                organization: Vec::new(),
                authentication: AzureAuthenticationArgs {
                    tenant: authentication.tenant,
                    ..Default::default()
                },
                no_cache: false,
            },
        ),
    }
}

fn resource_show_command(
    authentication: AzureAuthenticationArgs,
    resource: String,
    format: Option<OutputFormat>,
) -> Result<String> {
    let args = AzureResourceShowArgs {
        authentication,
        resource,
    };
    let format_flag = match format {
        None => "",
        Some(OutputFormat::Json) => " --output-format json",
        Some(OutputFormat::FacetPretty) => " --output-format facet-pretty",
        Some(OutputFormat::Text) => " --output-format text",
        Some(OutputFormat::Ansi) => " --output-format ansi",
        Some(OutputFormat::Auto) => " --output-format auto",
    };
    format_shell_command(format!("ct{format_flag} az resource show"), &args)
}

pub fn format_shell_command(mut command: String, args: &impl ToArgs) -> Result<String> {
    for arg in args.to_args()? {
        let arg = arg.to_string_lossy();
        command.push(' ');
        if arg
            .chars()
            .all(|c| c.is_alphanumeric() || "/-_.".contains(c))
        {
            command.push_str(&arg);
        } else {
            // The display command is copied into PowerShell on Windows and a POSIX shell elsewhere.
            command.push('\'');
            #[cfg(windows)]
            for c in arg.chars() {
                // PowerShell treats curly single quotes as string delimiters too.
                if matches!(c, '\'' | '‘' | '’' | '‚' | '‛') {
                    command.push(c);
                }
                command.push(c);
            }
            #[cfg(not(windows))]
            command.push_str(&arg.replace('\'', "'\\''"));
            command.push('\'');
        }
    }
    Ok(command)
}

impl MyApp {
    fn helix_cli_command(&self, target: &PortalTabTarget) -> Result<Option<String>> {
        let PortalTabTarget::HelixServer { server, view } = target else {
            return Ok(Some("ct helix server list".to_owned()));
        };
        let tab = self.tabs.active_id();
        let console_assignee = self
            .helix
            .server_url(server)
            .map_or_else(Default::default, |url| {
                self.helix.ticket_console_assignee(tab, url)
            });
        let account = self.helix.server_url(server).and_then(|url| {
            let catalogue = self.account_picker.catalogue.as_ref().ok()?;
            let selected = self.helix.selected_account(tab, url, catalogue)?;
            let alias = CloudTerrastodonAccountArgument::Alias(selected.alias.clone());
            Some(
                if catalogue
                    .resolve_bmc_helix(url, Some(&alias))
                    .is_ok_and(|resolved| resolved.id == selected.id)
                {
                    alias
                } else {
                    CloudTerrastodonAccountArgument::Id(selected.id)
                },
            )
        });
        let server = Some(server.clone());
        match view {
            PortalHelixServerView::Overview => format_shell_command(
                "ct helix server show".to_owned(),
                &BmcHelixServerShowArgs { name: server },
            ),
            PortalHelixServerView::WorkOrders => format_shell_command(
                "ct helix work-order list".to_owned(),
                &BmcHelixWorkOrderListArgs {
                    server,
                    account,
                    filter: None,
                    limit: BmcHelixWorkOrderListRequest::DEFAULT_LIMIT,
                    no_cache: false,
                },
            ),
            PortalHelixServerView::Tickets => format_shell_command(
                "ct helix ticket list".to_owned(),
                &BmcHelixTicketListArgs {
                    server,
                    account,
                    assignee: console_assignee,
                    limit: BmcHelixTicketListRequest::DEFAULT_LIMIT,
                    no_cache: false,
                },
            ),
            PortalHelixServerView::WorkOrder(id) => format_shell_command(
                "ct helix work-order show".to_owned(),
                &BmcHelixWorkOrderShowArgs {
                    server,
                    account,
                    work_order_id: id.clone(),
                    no_cache: false,
                },
            ),
            PortalHelixServerView::Ticket(id)
            | PortalHelixServerView::FilteredTicket { id, .. } => format_shell_command(
                "ct helix ticket show".to_owned(),
                &BmcHelixTicketShowArgs {
                    server,
                    account,
                    record_id: id.clone(),
                    assignee: view.ticket_assignee(console_assignee).unwrap_or_default(),
                    limit: BmcHelixTicketListRequest::DEFAULT_LIMIT,
                    no_cache: false,
                },
            ),
        }
        .map(Some)
    }

    fn portal_account_alias(
        &self,
        account_id: CloudTerrastodonAccountId,
    ) -> Option<&CloudTerrastodonAccountAlias> {
        let catalogue = self.account_picker.catalogue.as_ref().ok()?;
        Some(&catalogue.by_id(account_id).ok()?.alias)
    }

    /// Resolve an already displayed address without selecting its tab or
    /// dispatching an operation. Unvisited tabs use an available local ID.
    pub(crate) fn canvas_tab_address(&self, ui: &Ui, tab: PortalTabId) -> Option<String> {
        let target = self.tabs.tab(tab)?.target();
        if let Some(address) = self
            .portal_addresses
            .get(&tab)
            .filter(|a| &a.target == target)
        {
            let format = ui.data(|data| {
                data.get_temp::<PortalAddressFormat>(eframe::egui::Id::new((
                    "address-for-tab",
                    tab,
                )))
            });
            if let Some(value) = format
                .or_else(|| address.default_format())
                .and_then(|format| address.value(format))
            {
                return Some(value.to_owned());
            }
        }
        PortalAddress::identifier(target).or_else(|| {
            PortalAddress::cli_command(target, None, None)
                .ok()
                .flatten()
        })
    }

    pub(crate) fn show_portal_address(
        &mut self,
        ui: &mut Ui,
        target: &PortalTabTarget,
        omnibox: &mut PortalOmnibox,
    ) -> bool {
        let resolved_target = match target {
            PortalTabTarget::EntraUserSection {
                user: user @ EntraUserSubject::SignedIn,
                section,
            } if *section != EntraUserSection::Overview => user
                .user_id(&self.azure.entra_directory)
                .map(|id| section.target(EntraUserSubject::Directory(id)))
                .map_or(Cow::Borrowed(target), Cow::Owned),
            _ => Cow::Borrowed(target),
        };
        let target = resolved_target.as_ref();
        let window_id = self.tabs.active_window();
        let active_tab = self.tabs.active_id();
        let navigation = self.tabs.navigation;
        if target.page() == PortalPage::HelixServers {
            return PortalAddress {
                target: target.clone(),
                authentication: None,
                devops_authentication: None,
                account_alias: None,
                devops_project_name: None,
                application_client_id: None,
                canvas: None,
                cli_command: self.helix_cli_command(target),
                identifier: PortalAddress::identifier(target),
                azure_portal_url: None,
            }
            .show_in_scope(
                ui,
                &self.azure.resource_search,
                omnibox,
                window_id,
                Some(active_tab),
                Some(&navigation),
            );
        }
        if *target == PortalTabTarget::Page(PortalPage::Accounts) {
            return PortalAddress {
                target: target.clone(),
                authentication: None,
                devops_authentication: None,
                account_alias: None,
                devops_project_name: None,
                application_client_id: None,
                canvas: None,
                cli_command: Ok(self.account_manager.cli_command()),
                identifier: None,
                azure_portal_url: None,
            }
            .show_in_scope(
                ui,
                &self.azure.resource_search,
                omnibox,
                window_id,
                Some(active_tab),
                Some(&navigation),
            );
        }
        let authentication = self.ready_azure_authentication();
        if *target == PortalTabTarget::Page(PortalPage::AzureDevOpsAudit) {
            let cli_command = self
                .azure
                .azure_devops_organization
                .as_ref()
                .zip(authentication)
                .map(|(org, selection)| {
                    format_cli_command(
                        "dev-ops audit",
                        &AzureDevOpsAuditArgs::new(
                            org.clone(),
                            authentication_args(
                                selection,
                                self.portal_account_alias(selection.account_id),
                            ),
                        ),
                    )
                })
                .transpose();
            return PortalAddress {
                target: target.clone(),
                authentication,
                devops_authentication: None,
                account_alias: None,
                devops_project_name: None,
                application_client_id: None,
                canvas: None,
                cli_command,
                identifier: None,
                azure_portal_url: None,
            }
            .show_in_scope(
                ui,
                &self.azure.resource_search,
                omnibox,
                window_id,
                Some(active_tab),
                Some(&navigation),
            );
        }
        let (devops_authentication, devops_project_name) = match target {
            PortalTabTarget::AzureDevOpsOrganization { organization, view }
                if *view != PortalAzureDevOpsOrganizationView::Overview =>
            {
                (
                    self.ready_azure_devops_authentication_for(organization),
                    None,
                )
            }
            PortalTabTarget::AzureDevOpsProject {
                organization,
                project,
                ..
            } => (
                self.ready_azure_devops_authentication_for(organization),
                self.azure_devops_project_name_in(&self.azure, organization, *project),
            ),
            PortalTabTarget::AzureDevOpsPipeline { organization, .. }
            | PortalTabTarget::AzureDevOpsWorkItem { organization, .. } => (
                self.ready_azure_devops_authentication_for(organization),
                None,
            ),
            PortalTabTarget::AzureDevOpsPipelineRun(run) => (
                self.ready_azure_devops_authentication_for(&run.organization),
                None,
            ),
            _ => (None, None),
        };
        let account_alias = devops_authentication
            .and_then(|selection| AuthenticationSelection::from(selection).account_id())
            .or_else(|| authentication.map(|selection| selection.account_id))
            .and_then(|id| self.portal_account_alias(id));
        let application_client_id = match *target {
            PortalTabTarget::EntraAppRegistration(id)
            | PortalTabTarget::EntraAppRegistrationSection { id, .. } => self
                .azure
                .entra_directory
                .app_registration(id)
                .map(|registration| registration.app_id),
            PortalTabTarget::EntraServicePrincipal(id) => self
                .azure
                .entra_directory
                .service_principal(id)
                .map(|principal| principal.app_id),
            _ => None,
        };
        let active_cost_cli = match target {
            PortalTabTarget::ScopeView {
                scope,
                view: PortalScopeView::CostAnalysis,
            } if authentication.is_some() => {
                self.azure.scope_cost.analysis_state(scope).map(|state| {
                    cost_query_cli_command(scope, state, authentication, account_alias)
                })
            }
            _ => None,
        };
        let active_cost_cli_text = active_cost_cli
            .as_ref()
            .and_then(|res| res.as_ref().ok())
            .and_then(Option::as_deref);
        let tab = self.tabs.active_id();
        let canvas = self.canvases.address(target);
        if self.portal_addresses.get(&tab).is_none_or(|address| {
            &address.target != target
                || address.authentication != authentication
                || address.devops_authentication != devops_authentication
                || address.account_alias.as_ref() != account_alias
                || address.devops_project_name.as_deref() != devops_project_name
                || address.application_client_id != application_client_id
                || address.canvas != canvas
                || (active_cost_cli.is_some()
                    && address.cli_command.as_ref().ok().and_then(Option::as_deref)
                        != active_cost_cli_text)
        }) {
            let address = PortalAddress {
                target: target.clone(),
                authentication,
                devops_authentication,
                account_alias: account_alias.cloned(),
                devops_project_name: devops_project_name.map(str::to_owned),
                application_client_id,
                cli_command: match (
                    canvas.as_ref(),
                    self.canvas_command,
                    devops_authentication,
                    active_cost_cli,
                ) {
                    (Some(address), Some(format), _, _) => format(address.clone()).map(Some),
                    (_, _, Some(selection), _) => PortalAddress::devops_cli_command(
                        target,
                        selection,
                        account_alias,
                        Some(&self.azure.azure_devops_projects),
                    ),
                    (_, _, None, Some(cost_cli)) => cost_cli,
                    (_, _, None, None) => {
                        PortalAddress::cli_command(target, authentication, account_alias)
                    }
                },
                canvas,
                identifier: PortalAddress::identifier(target),
                azure_portal_url: match target {
                    PortalTabTarget::AzureDevOpsProject {
                        organization, view, ..
                    } => devops_project_name.map(|name| view.portal_url(organization, name)),
                    _ => PortalAddress::azure_portal_url(
                        target,
                        authentication.map(|selection| selection.tenant_id),
                        application_client_id,
                    ),
                },
            };
            self.portal_addresses.insert(tab, address);
        }
        self.portal_addresses.get(&tab).is_some_and(|address| {
            address.show_in_scope(
                ui,
                &self.azure.resource_search,
                omnibox,
                window_id,
                Some(active_tab),
                Some(&navigation),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_browser_control::PortalBrowserControl;
    use crate::portal_browser_control::PortalBrowserControlCloudExt;
    use crate::portal_tabs::PortalTabs;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_azure::AzureResourceGroupId;
    use cloud_terrastodon_azure::AzureStorageAccountBlobContainerId;
    use cloud_terrastodon_azure::AzureStorageAccountId;
    use cloud_terrastodon_azure::ScopeImpl;
    use cloud_terrastodon_azure::SubscriptionId;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;

    #[test]
    fn compact_omnibox_shares_the_controls_center_and_the_dropdown_outline() {
        let context = Context::default();
        let address = PortalAddress {
            target: PortalTabTarget::Page(PortalPage::Resources),
            authentication: None,
            devops_authentication: None,
            account_alias: None,
            devops_project_name: None,
            application_client_id: None,
            canvas: None,
            cli_command: Ok(Some("ct az resource list".to_owned())),
            identifier: None,
            azure_portal_url: Some("https://portal.azure.com/".to_owned()),
        };
        let tabs = PortalTabs::default();
        let mut centers = [0.0; 2];
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(620.0, 80.0))),
                ..Default::default()
            },
            |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), PortalBrowserControl::SIZE),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        centers[0] = PortalBrowserControl::Back
                            .show_ct(ui, true, &tabs)
                            .rect
                            .center()
                            .y;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            centers[1] = PortalBrowserControl::History
                                .show_ct(ui, true, &tabs)
                                .rect
                                .center()
                                .y;
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                address.show(ui, "", &mut PortalOmnibox::default());
                            });
                        });
                    },
                );
            },
        );
        output.textures_delta.clear();
        let outline = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Rect(shape) if shape.corner_radius.nw > 0 && !shape.stroke.is_empty() => {
                    Some(shape)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(outline.rect.height(), 28.0);
        assert_eq!(outline.corner_radius.nw, 14);
        assert!(
            centers
                .iter()
                .all(|y| (y - outline.rect.center().y).abs() < 0.01)
        );
        assert!(output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, Shape::Rect(shape)
                if shape.rect == outline.rect && shape.corner_radius == outline.corner_radius
                    && shape.fill != Color32::TRANSPARENT
                    && clipped.clip_rect.min == outline.rect.min
                    && clipped.clip_rect.bottom() == outline.rect.bottom()
                    && clipped.clip_rect.right() < outline.rect.right())
        }));
    }

    #[test]
    fn shell_addresses_follow_the_selected_conversation_without_a_tenant() -> Result<()> {
        use crate::chat_view::ChatView;
        use cloud_terrastodon_shell::AgentChatThreadId;
        let target = PortalTabTarget::Page(PortalPage::SHELL_HOME);
        assert_eq!(
            PortalAddress::cli_command(&target, None, None)?.as_deref(),
            Some("ct agent chat list")
        );
        let id = AgentChatThreadId::new();
        let target = PortalTabTarget::Chat {
            id,
            view: ChatView::Conversation,
        };
        assert_eq!(
            PortalAddress::cli_command(&target, None, None)?,
            Some(format!("ct agent chat show {id}"))
        );
        Ok(())
    }

    #[test]
    fn subscriptions_list_has_a_portal_url_without_a_selected_tenant() {
        let target = PortalTabTarget::Page(PortalPage::Subscriptions);
        assert_eq!(
            PortalAddress::azure_portal_url(&target, None, None).as_deref(),
            Some("https://portal.azure.com/#view/Microsoft_Azure_Billing/SubscriptionsBladeV2")
        );
    }

    #[test]
    fn app_registration_portal_address_uses_the_client_id_and_selected_tenant() -> Result<()> {
        let tenant_id = "00000000-0000-0000-0000-000000000001".parse()?;
        let object_id = "00000000-0000-0000-0000-000000000002".parse()?;
        let client_id = "00000000-0000-0000-0000-000000000003".parse()?;
        let target = EntraApplicationRegistrationSection::CertificatesAndSecrets.target(object_id);
        assert!(PortalAddress::azure_portal_url(&target, Some(tenant_id), None).is_none());
        assert_eq!(
            PortalAddress::azure_portal_url(&target, Some(tenant_id), Some(client_id)).as_deref(),
            Some(
                "https://portal.azure.com/#@00000000-0000-0000-0000-000000000001/view/Microsoft_AAD_RegisteredApps/ApplicationMenuBlade/~/Credentials/appId/00000000-0000-0000-0000-000000000003/isMSAApp~/false"
            ),
        );
        Ok(())
    }

    #[test]
    fn project_agent_pools_address_keeps_the_collection_and_project_scope() -> Result<()> {
        use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;

        let organization = "https://dev.example.test/tfs/Synthetic%20collection".parse()?;
        let project_id = "00000000-0000-0000-0000-000000000001";
        let account_id = "00000000-0000-0000-0000-000000000002";
        let alias = "automation’s pat".parse()?;
        let view = PortalAzureDevOpsProjectView::AgentPools;
        let target = view.target(&organization, project_id.parse()?);
        let command = PortalAddress::devops_cli_command(
            &target,
            AzureDevOpsAuthSelection::PersonalAccessToken {
                account_id: account_id.parse()?,
            },
            Some(&alias),
            None,
        )?
        .unwrap();
        assert!(command.starts_with("ct az devops agent pool entitlement list "));
        assert!(command.contains(&organization.expanded_form()));
        assert!(command.contains(&format!("--project {project_id}")));
        #[cfg(windows)]
        assert!(command.contains("--account 'automation’’s pat'"));
        #[cfg(not(windows))]
        assert!(command.contains("--account 'automation’s pat'"));
        assert!(command.contains("--auth-source pat"));
        assert_eq!(
            PortalAddress::identifier(&target).as_deref(),
            Some(project_id)
        );
        assert_eq!(
            view.portal_url(&organization, "Synthetic project"),
            "https://dev.example.test/tfs/Synthetic%20collection/Synthetic%20project/_settings/agentqueues"
        );
        Ok(())
    }

    #[test]
    fn work_item_addresses_keep_the_collection_project_and_work_item_scope() -> Result<()> {
        let organization = "https://dev.example.test/tfs/Synthetic%20collection";
        let project = "00000000-0000-0000-0000-000000000001";
        let target = PortalTabTarget::AzureDevOpsWorkItem {
            organization: Box::new(organization.parse()?),
            project: project.parse()?,
            id: "42".parse()?,
        };
        let command = PortalAddress::devops_cli_command(
            &target,
            AzureDevOpsAuthSelection::PersonalAccessToken {
                account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            },
            None,
            None,
        )?
        .unwrap();
        assert!(command.starts_with("ct az devops work-item show "));
        assert!(command.contains(organization));
        assert!(command.contains(&format!("--project {project}")));
        assert!(command.split_whitespace().any(|argument| argument == "42"));
        assert_eq!(
            PortalAddress::azure_portal_url(&target, None, None),
            Some(format!("{organization}/{project}/_workitems/edit/42"))
        );
        assert_eq!(PortalAddress::identifier(&target).as_deref(), Some("42"));
        Ok(())
    }

    #[test]
    fn resource_overview_link_uses_the_selected_tenant_and_escapes_the_id() -> Result<()> {
        let target = PortalTabTarget::ResourceGroup(
            concat!(
                "/subscriptions/00000000-0000-0000-0000-000000000001",
                "/resourceGroups/équipe(test)"
            )
            .parse::<AzureResourceGroupId>()?,
        );
        let tenant_id = "00000000-0000-0000-0000-000000000002".parse()?;
        assert!(PortalAddress::azure_portal_url(&target, None, None).is_none());
        let url = PortalAddress::azure_portal_url(&target, Some(tenant_id), None).unwrap();
        assert_eq!(
            url,
            concat!(
                "https://portal.azure.com/#@00000000-0000-0000-0000-000000000002/resource",
                "/subscriptions/00000000-0000-0000-0000-000000000001",
                "/resourceGroups/%C3%A9quipe%28test%29/overview"
            )
        );
        Ok(())
    }

    #[test]
    fn nested_resource_address_uses_the_full_id_and_output_format() -> Result<()> {
        let id = concat!(
            "/subscriptions/00000000-0000-0000-0000-000000000001",
            "/resourceGroups/synthetic(group)",
            "/providers/Microsoft.Compute/galleries/example/images/child/versions/1.0.0",
        );
        let authentication = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        let target = PortalTabTarget::ResourceOutput {
            resource: PortalResourceScope::Resource(Box::new(ScopeImpl::from(id))).output_target(),
            format: OutputFormat::Json,
        };
        let command = PortalAddress::cli_command(&target, Some(authentication), None)?
            .ok_or_else(|| eyre::eyre!("expected a copyable resource command"))?;
        assert!(command.starts_with("ct --output-format json az resource show "));
        assert!(command.contains(&format!("'{id}'")));
        assert_eq!(PortalAddress::identifier(&target).as_deref(), Some(id));
        Ok(())
    }

    #[test]
    fn storage_scope_views_address_the_selected_account() -> Result<()> {
        let alias = "personal".parse()?;
        let id = concat!(
            "/subscriptions/00000000-0000-0000-0000-000000000001",
            "/resourceGroups/synthetic-group",
            "/providers/Microsoft.Storage/storageAccounts/syntheticstore",
        )
        .parse::<AzureStorageAccountId>()?;
        let authentication = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        for (view, command) in [
            (
                PortalScopeView::StorageExplorer,
                "ct az storage blob container list",
            ),
            (PortalScopeView::Networking, "ct az storage account show"),
        ] {
            let target = PortalTabTarget::ScopeView {
                scope: PortalResourceScope::StorageAccount(id.clone()),
                view,
            };
            let address =
                PortalAddress::cli_command(&target, Some(authentication), Some(&alias))?.unwrap();
            assert!(address.starts_with(command));
            assert!(address.contains(&id.expanded_form()));
            assert!(address.contains("--account personal"));
            assert!(address.contains(&format!("--tenant {}", authentication.tenant_id)));
        }
        Ok(())
    }

    #[test]
    fn storage_container_address_quotes_special_names_and_uses_the_full_identity() -> Result<()> {
        let storage_account = AzureStorageAccountId::try_new(
            AzureResourceGroupId::try_new(
                "00000000-0000-0000-0000-000000000001",
                "synthetic(group)",
            )?,
            "syntheticstore",
        )?;
        let container = AzureStorageAccountBlobContainerId {
            storage_account_id: storage_account.clone(),
            container_name: "$web".parse()?,
        };
        let resource_id = container.to_string();
        let target = PortalTabTarget::StorageContainer(container);
        let authentication = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };

        let command = PortalAddress::cli_command(&target, Some(authentication), None)?.unwrap();
        assert!(command.starts_with("ct az storage blob container show "));
        assert!(command.contains("--container '$web'"));
        assert!(command.contains(&format!("'{}'", storage_account.expanded_form())));
        assert!(command.contains(&authentication.account_id.to_string()));
        assert_eq!(PortalAddress::identifier(&target), Some(resource_id));
        assert_eq!(
            PortalAddress::azure_portal_url(&target, Some(authentication.tenant_id), None),
            PortalAddress::azure_portal_url(
                &PortalTabTarget::StorageAccount(storage_account),
                Some(authentication.tenant_id),
                None,
            )
        );
        Ok(())
    }

    #[test]
    fn output_format_is_part_of_the_copyable_command_address() -> Result<()> {
        let id = concat!(
            "/subscriptions/00000000-0000-0000-0000-000000000001",
            "/resourceGroups/synthetic-group",
            "/providers/Microsoft.Storage/storageAccounts/syntheticstore",
        )
        .parse::<AzureStorageAccountId>()?;
        let authentication = Some(AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        });
        for (format, flag) in [
            (OutputFormat::Json, "json"),
            (OutputFormat::FacetPretty, "facet-pretty"),
            (OutputFormat::Text, "text"),
        ] {
            let target = PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::StorageAccount(id.clone()),
                format,
            };
            let address = PortalAddress::cli_command(&target, authentication, None)?.unwrap();
            assert!(address.starts_with(&format!(
                "ct --output-format {flag} az storage account show "
            )));
            assert!(address.contains(&id.expanded_form()));
        }
        Ok(())
    }

    #[test]
    fn scoped_output_keeps_the_resource_id_and_overview_url() -> Result<()> {
        let subscription: SubscriptionId = "00000000-0000-0000-0000-000000000001".parse()?;
        let group = AzureResourceGroupId::try_new(subscription, "synthetic-group")?;
        let tenant_id = "00000000-0000-0000-0000-000000000002".parse()?;
        for (scope, id) in [
            (
                PortalResourceScope::Subscription(subscription),
                subscription.expanded_form(),
            ),
            (
                PortalResourceScope::ResourceGroup(group.clone()),
                group.expanded_form(),
            ),
        ] {
            let overview = scope.overview();
            let output = PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::Scope(scope),
                format: OutputFormat::Text,
            };
            assert_eq!(PortalAddress::identifier(&output), Some(id));
            assert_eq!(
                PortalAddress::azure_portal_url(&output, Some(tenant_id), None),
                PortalAddress::azure_portal_url(&overview, Some(tenant_id), None)
            );
        }
        Ok(())
    }

    #[test]
    fn directory_object_address_keeps_the_object_and_account_ids() -> Result<()> {
        let object_id = "00000000-0000-0000-0000-000000000001";
        let account_id = "00000000-0000-0000-0000-000000000002";
        let authentication = AzureBearerAuthenticationSelection {
            account_id: account_id.parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        for (target, operation) in [
            (PortalTabTarget::EntraUser(object_id.parse()?), "user show"),
            (
                PortalTabTarget::EntraGroup(object_id.parse()?),
                "group search",
            ),
            (
                PortalTabTarget::EntraAppRegistration(object_id.parse()?),
                "application-registration show",
            ),
            (
                EntraApplicationRegistrationSection::CertificatesAndSecrets
                    .target(object_id.parse()?),
                "application-registration show",
            ),
        ] {
            let command = PortalAddress::cli_command(&target, Some(authentication), None)?.unwrap();
            assert!(command.starts_with(&format!("ct az entra {operation} ")));
            assert!(command.contains(object_id));
            assert!(command.contains(account_id));
            assert_eq!(
                PortalAddress::identifier(&target).as_deref(),
                Some(object_id)
            );
        }
        Ok(())
    }

    #[test]
    fn directory_permission_scan_address_uses_the_tenant_default_account() -> Result<()> {
        let user_id = "00000000-0000-0000-0000-000000000001";
        let account_id = "00000000-0000-0000-0000-000000000002";
        let tenant_id = "00000000-0000-0000-0000-000000000003";
        let authentication = AzureBearerAuthenticationSelection {
            account_id: account_id.parse()?,
            tenant_id: tenant_id.parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        let target = EntraUserSection::AzureDevOpsPermissions
            .target(EntraUserSubject::Directory(user_id.parse()?));
        let command = PortalAddress::cli_command(&target, Some(authentication), None)?.unwrap();
        let flags = command
            .strip_prefix("ct az devops entra-permissions ")
            .unwrap();
        assert!(command.contains(&format!("--user {user_id}")));
        assert!(command.contains(&format!("--tenant {tenant_id}")));
        assert!(!command.contains("--account"));
        let args = flags.split_whitespace().collect::<Vec<_>>();
        let parsed = figue::from_slice::<AzureDevOpsEntraPermissionsArgs>(&args)
            .into_result()
            .expect("the generated permission scan command should parse")
            .get();
        assert_eq!(parsed.user, Some(user_id.parse()?));
        Ok(())
    }

    #[test]
    fn app_registration_permission_scan_address_keeps_the_page_account() -> Result<()> {
        let object_id = "00000000-0000-0000-0000-000000000001".parse()?;
        let authentication = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        let target = EntraApplicationRegistrationSection::AzureDevOpsPermissions.target(object_id);
        let command = PortalAddress::cli_command(&target, Some(authentication), None)?.unwrap();
        let flags = command
            .strip_prefix("ct az devops entra-permissions ")
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>();
        let parsed = figue::from_slice::<AzureDevOpsEntraPermissionsArgs>(&flags)
            .into_result()
            .expect("the generated permission scan command should parse")
            .get();
        assert_eq!(parsed.application, Some(object_id));
        assert_eq!(
            parsed.authentication.to_args()?,
            authentication_args(authentication, None).to_args()?
        );
        Ok(())
    }

    #[test]
    fn cost_management_scope_views_format_cli_and_portal_blade_addresses() -> Result<()> {
        let subscription: SubscriptionId = "00000000-0000-0000-0000-000000000001".parse()?;
        let authentication = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000002".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
        };
        let scope = PortalResourceScope::Subscription(subscription);
        for (view, expected_cmd, expected_blade) in [
            (
                PortalScopeView::CostAnalysis,
                "ct az cost query ",
                "/costAnalysis",
            ),
            (
                PortalScopeView::Budgets,
                "ct az cost budget list ",
                "/budgets",
            ),
            (
                PortalScopeView::CostAlerts,
                "ct az cost alert list ",
                "/costAlerts",
            ),
            (
                PortalScopeView::Invoices,
                "ct az cost invoice list ",
                "/invoices",
            ),
        ] {
            let target = PortalTabTarget::ScopeView {
                scope: scope.clone(),
                view,
            };
            let command = PortalAddress::cli_command(&target, Some(authentication), None)?.unwrap();
            assert!(
                command.starts_with(expected_cmd),
                "unexpected command for {view:?}: {command}"
            );
            assert!(command.contains(&subscription.to_string()));
            let url =
                PortalAddress::azure_portal_url(&target, Some(authentication.tenant_id), None)
                    .unwrap();
            assert!(
                url.ends_with(expected_blade),
                "unexpected portal URL for {view:?}: {url}"
            );
            assert_eq!(
                PortalAddress::identifier(&target).as_deref(),
                Some(subscription.expanded_form().as_str())
            );
        }
        Ok(())
    }
}
