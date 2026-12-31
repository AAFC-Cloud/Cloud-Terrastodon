use crate::authorization_request_view::AuthorizationRequestView;
use crate::canvas::CanvasView;
use crate::diagnostic_view::DiagnosticView;
use crate::entra_application_registration_section::EntraApplicationRegistrationSection;
use crate::entra_group_section::EntraGroupSection;
use crate::entra_user_section::EntraUserSection;
use crate::entra_user_subject::EntraUserSubject;
use crate::notebook_view::NotebookView;
use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_azure_devops_pipeline_run_target::PortalAzureDevOpsPipelineRunTarget;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_helix_server_view::PortalHelixServerView;
use crate::portal_page::PortalPage;
use crate::portal_resource_output_target::PortalResourceOutputTarget;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_scope_view::PortalScopeView;
use crate::registry_view::RegistryView;
use crate::resource_output::format_label;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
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
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::ScopeImpl;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::RuleCheckId;
use cloud_terrastodon_ui_shell::shell_theme_id::ShellThemeId;
use cloud_terrastodon_ui_shell::shell_theme_section::ShellThemeSection;
use facet::Facet;
use std::borrow::Cow;
use std::path::PathBuf;
use uuid::Uuid;

/// The identity of a view that can be opened in the portal.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[repr(C)]
pub enum PortalTabTarget {
    ChatCreate,
    TabHistory,
    /// Session-only reference. No diagnostic data or paths enter tab history.
    Diagnostic {
        id: Uuid,
        view: DiagnosticView,
    },
    AuthorizationRequest {
        check: RuleCheckId,
        view: AuthorizationRequestView,
    },
    RuleHistory(Option<CommandProfileId>),
    RuleActivity {
        profile: CommandProfileId,
        rule: AgentRuleId,
    },
    RuleProfile {
        profile: CommandProfileId,
        rule: Option<AgentRuleId>,
    },
    Chat {
        id: cloud_terrastodon_shell::AgentChatThreadId,
        view: crate::chat_view::ChatView,
    },
    Registry(RegistryView),
    ModAdd,
    ModVersion(String),
    Operation {
        owner: String,
        address: Box<cloud_terrastodon_shell::OperationAddress>,
    },
    Page(PortalPage),
    ResourceGroup(AzureResourceGroupId),
    Subscription(SubscriptionId),
    ScopeView {
        scope: PortalResourceScope,
        view: PortalScopeView,
    },
    ResourcesOfType(ResourceType),
    ManagementGroup(ManagementGroupId),
    StorageAccount(AzureStorageAccountId),
    Resource(Box<ScopeImpl>),
    EntraUser(EntraUserId),
    EntraGroup(EntraGroupId),
    EntraGroupSelection {
        group_ids: Vec<EntraGroupId>,
        authentication: AzureBearerAuthenticationSelection,
    },
    ResourceOutput {
        resource: PortalResourceOutputTarget,
        format: OutputFormat,
    },
    LocalPath(PathBuf),
    EntraAppRegistration(EntraApplicationObjectId),
    StorageContainer(AzureStorageAccountBlobContainerId),
    AzureDevOpsOrganization {
        organization: Box<AzureDevOpsOrganizationUrl>,
        view: PortalAzureDevOpsOrganizationView,
    },
    AzureTenant(AzureTenantId),
    AzureDevOpsProject {
        organization: Box<AzureDevOpsOrganizationUrl>,
        project: AzureDevOpsProjectId,
        view: PortalAzureDevOpsProjectView,
    },
    HelixServer {
        server: BmcHelixServerName,
        view: PortalHelixServerView,
    },
    EntraGroupSection {
        group_id: EntraGroupId,
        section: EntraGroupSection,
    },
    EntraUserSection {
        user: EntraUserSubject,
        section: EntraUserSection,
    },
    EntraAppRegistrationSection {
        id: EntraApplicationObjectId,
        section: EntraApplicationRegistrationSection,
    },
    EntraServicePrincipal(EntraServicePrincipalObjectId),
    AzureDevOpsPipeline {
        organization: Box<AzureDevOpsOrganizationUrl>,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        view: PortalAzureDevOpsPipelineView,
    },
    AzureDevOpsWorkItem {
        organization: Box<AzureDevOpsOrganizationUrl>,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    },
    AzureDevOpsPipelineRun(Box<PortalAzureDevOpsPipelineRunTarget>),
    Notebook {
        id: NotebookId,
        view: NotebookView,
    },
    ThemeResource {
        theme_id: ShellThemeId,
        section: ShellThemeSection,
    },
    CanvasFolders,
    Canvas {
        id: CanvasId,
        view: CanvasView,
    },
}

impl PortalTabTarget {
    /// Lift a project visit recorded before project sections had their own destination.
    pub(crate) fn into_current(self) -> Self {
        match self {
            Self::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Project(project),
            } => Self::AzureDevOpsProject {
                organization,
                project,
                view: PortalAzureDevOpsProjectView::Overview,
            },
            target => target,
        }
    }

    /// Open the known overview for a typed ARM scope or the general resource view.
    pub(crate) fn from_arm_scope(scope: &ScopeImpl) -> Self {
        match scope {
            ScopeImpl::ResourceGroup(id) => Self::ResourceGroup(id.clone()),
            ScopeImpl::Subscription(id) => Self::Subscription(*id),
            ScopeImpl::ManagementGroup(id) => Self::ManagementGroup(id.clone()),
            ScopeImpl::StorageAccount(id) => Self::StorageAccount(id.clone()),
            id => Self::Resource(Box::new(id.clone())),
        }
    }

    pub fn title(&self) -> Cow<'_, str> {
        match self {
            Self::Page(page) => Cow::Borrowed(page.title()),
            Self::Registry(view) => view.title(),
            Self::Diagnostic { view, .. } => Cow::Borrowed(view.title()),
            Self::ChatCreate => Cow::Borrowed("Create chat"),
            Self::Chat { view, .. } => Cow::Borrowed(view.label()),
            Self::ModAdd => Cow::Borrowed("Add mod"),
            Self::ModVersion(key) => Cow::Owned(key.split_once('@').map_or_else(
                || key.clone(),
                |(id, digest)| format!("{id} · {}", digest.chars().take(8).collect::<String>()),
            )),
            Self::Operation { address, .. } => Cow::Owned(address.operation()),
            Self::ResourceGroup(id) => Cow::Owned(id.resource_group_name.to_string()),
            Self::Subscription(id) => Cow::Owned(id.to_string()),
            Self::ScopeView { scope, view } => {
                Cow::Owned(format!("{} · {}", scope.overview().title(), view.label()))
            }
            Self::ResourcesOfType(kind) => Cow::Borrowed(kind.as_ref()),
            Self::ManagementGroup(id) => Cow::Borrowed(id.name()),
            Self::StorageAccount(id) => Cow::Borrowed(id.storage_account_name.as_str()),
            Self::StorageContainer(id) => Cow::Borrowed(id.container_name.as_str()),
            Self::AzureDevOpsOrganization { organization, view } => match view {
                PortalAzureDevOpsOrganizationView::Overview => Cow::Borrowed(organization.name()),
                PortalAzureDevOpsOrganizationView::Projects => {
                    Cow::Owned(format!("{} · Projects", organization.name()))
                }
                PortalAzureDevOpsOrganizationView::Users => {
                    Cow::Owned(format!("{} · Users", organization.name()))
                }
                PortalAzureDevOpsOrganizationView::Project(id) => {
                    Cow::Owned(format!("Project {id}"))
                }
            },
            Self::AzureDevOpsProject { project, view, .. } => {
                if *view == PortalAzureDevOpsProjectView::Overview {
                    Cow::Owned(format!("Project {project}"))
                } else {
                    Cow::Owned(format!("Project {project} · {}", view.label()))
                }
            }
            Self::AzureDevOpsPipeline {
                definition_id,
                view,
                ..
            } => {
                if *view == PortalAzureDevOpsPipelineView::RunHistory {
                    Cow::Owned(format!("Pipeline {definition_id}"))
                } else {
                    Cow::Owned(format!("Pipeline {definition_id} · {}", view.label()))
                }
            }
            Self::AzureDevOpsWorkItem { id, .. } => Cow::Owned(format!("Work item {id}")),
            Self::AzureDevOpsPipelineRun(run) => Cow::Owned(format!("Run {}", run.build_id)),
            Self::HelixServer { server, view } => match view {
                PortalHelixServerView::Overview => Cow::Owned(server.to_string()),
                PortalHelixServerView::WorkOrders => Cow::Owned(format!("{server} · Work orders")),
                PortalHelixServerView::Tickets => Cow::Owned(format!("{server} · Tickets")),
                PortalHelixServerView::WorkOrder(id) => Cow::Owned(id.to_string()),
                PortalHelixServerView::Ticket(id)
                | PortalHelixServerView::FilteredTicket { id, .. } => Cow::Borrowed(id.as_str()),
            },
            Self::EntraUser(id) => Cow::Owned(format!("User {id}")),
            Self::EntraUserSection { user, section } => {
                Cow::Owned(format!("{} · {}", user.overview().title(), section.title()))
            }
            Self::AzureTenant(id) => Cow::Owned(id.to_string()),
            Self::EntraGroupSelection { group_ids, .. } => {
                Cow::Owned(format!("Review {} Entra group(s)", group_ids.len()))
            }
            Self::EntraGroup(id) => Cow::Owned(format!("Group {id}")),
            Self::EntraGroupSection { group_id, section } => {
                Cow::Owned(format!("Group {group_id} · {}", section.title()))
            }
            Self::EntraAppRegistration(id) => Cow::Owned(format!("App registration {id}")),
            Self::EntraServicePrincipal(id) => Cow::Owned(format!("Enterprise application {id}")),
            Self::EntraAppRegistrationSection { id, section } => {
                Cow::Owned(format!("App registration {id} · {}", section.title()))
            }
            Self::Resource(id) => {
                let full = id.expanded_form();
                Cow::Owned(
                    full.rsplit('/')
                        .find(|part| !part.is_empty())
                        .unwrap_or(&full)
                        .to_owned(),
                )
            }
            Self::ResourceOutput { resource, format } => Cow::Owned(format!(
                "{} · {}",
                resource.overview().title(),
                format_label(*format)
            )),
            Self::LocalPath(path) => path
                .file_name()
                .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy()),
            Self::TabHistory => Cow::Borrowed("Tab history"),
            Self::AuthorizationRequest { check, view } => {
                Cow::Owned(format!("{} · {}", view.title(), check.short()))
            }
            Self::RuleHistory(None) => Cow::Borrowed("Authorization requests"),
            Self::RuleActivity { rule, .. } => Cow::Owned(format!("Rule history · {rule}")),
            Self::RuleHistory(Some(profile)) => Cow::Owned(format!("Rule history · {profile}")),
            Self::RuleProfile {
                profile,
                rule: None,
            } => Cow::Owned(format!("Profile {profile}")),
            Self::RuleProfile {
                profile,
                rule: Some(id),
            } => Cow::Owned(format!("{profile} · {id}")),
            Self::CanvasFolders => Cow::Borrowed("Excalidraw · Folders"),
            Self::Canvas { id, view } => Cow::Owned(format!("Canvas {id} · {}", view.label())),
            Self::Notebook { id, view } => {
                if *view == NotebookView::Editor {
                    Cow::Owned(format!("Notebook {id}"))
                } else {
                    Cow::Owned(format!("Notebook {id} · {}", view.label()))
                }
            }
            Self::ThemeResource { theme_id, section } => {
                if *section == ShellThemeSection::Overview {
                    Cow::Borrowed(theme_id.as_str())
                } else {
                    Cow::Owned(format!("{theme_id} · {}", section.label()))
                }
            }
        }
    }

    pub fn page(&self) -> PortalPage {
        match self {
            Self::Page(page) => *page,
            Self::Registry(_) => PortalPage::Registry,
            Self::Diagnostic { .. } => PortalPage::Logs,
            Self::TabHistory | Self::AuthorizationRequest { .. } | Self::RuleHistory(None) => {
                PortalPage::History
            }
            Self::RuleHistory(Some(_)) | Self::RuleActivity { .. } | Self::RuleProfile { .. } => {
                PortalPage::AgentChatTools
            }
            Self::ChatCreate | Self::Chat { .. } => PortalPage::AgentChat,
            Self::Operation { .. } | Self::ModAdd | Self::ModVersion(_) => PortalPage::Mods,
            Self::ResourceGroup(_) => PortalPage::ResourceGroups,
            Self::Subscription(_) => PortalPage::Subscriptions,
            Self::ScopeView { scope, .. } => scope.inventory(),
            Self::ResourcesOfType(_) => PortalPage::Resources,
            Self::ManagementGroup(_) => PortalPage::ManagementGroups,
            Self::StorageAccount(_) | Self::StorageContainer(_) => PortalPage::StorageAccounts,
            Self::Resource(_) => PortalPage::Resources,
            Self::EntraUser(_) => PortalPage::EntraUsers,
            Self::EntraUserSection { user, .. } => user.page(),
            Self::EntraServicePrincipal(_) => PortalPage::Entra,
            Self::AzureTenant(_) => PortalPage::AzureTenants,
            Self::EntraGroupSelection { .. }
            | Self::EntraGroup(_)
            | Self::EntraGroupSection { .. } => PortalPage::EntraGroups,
            Self::EntraAppRegistration(_) | Self::EntraAppRegistrationSection { .. } => {
                PortalPage::EntraAppRegistrations
            }
            Self::AzureDevOpsOrganization { .. }
            | Self::AzureDevOpsProject { .. }
            | Self::AzureDevOpsPipeline { .. }
            | Self::AzureDevOpsPipelineRun(_)
            | Self::AzureDevOpsWorkItem { .. } => PortalPage::AzureDevOpsOrganizations,
            Self::HelixServer { .. } => PortalPage::HelixServers,
            Self::ResourceOutput { resource, .. } => resource.inventory(),
            Self::LocalPath(_) => PortalPage::WorkDirs,
            Self::Notebook { .. } => PortalPage::Notebooks,
            Self::CanvasFolders | Self::Canvas { .. } => PortalPage::Excalidraw,
            Self::ThemeResource { .. } => PortalPage::Theme,
        }
    }
}
