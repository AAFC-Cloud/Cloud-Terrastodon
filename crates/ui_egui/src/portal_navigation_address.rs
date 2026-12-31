use crate::chat_view::ChatView;
use crate::entra_group_section::EntraGroupSection;
use crate::entra_user_section::EntraUserSection;
use crate::entra_user_subject::EntraUserSubject;
use crate::notebook_view::NotebookView;
use crate::portal_azure_devops_organization_view::PortalAzureDevOpsOrganizationView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_page::PortalPage;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_shell::ChatInspection;
use cloud_terrastodon_shell::EntraUserInspection;
use cloud_terrastodon_shell::NavigationAddress;
use cloud_terrastodon_shell::NotebookInspection;
use cloud_terrastodon_shell::PortalLocation;
use cloud_terrastodon_shell::ProjectInspection;
use eyre::Result;
use eyre::bail;

impl PortalTabTarget {
    /// Right-click routes can be discovered before the rendering tab's account
    /// is available. Keep this explicit when adding a new page family.
    pub(crate) fn can_favorite(&self) -> bool {
        matches!(
            self,
            Self::Page(
                PortalPage::Favorites
                    | PortalPage::Notebooks
                    | PortalPage::AzureDevOpsOrganizations
                    | PortalPage::EntraGroups
            ) | Self::Page(
                PortalPage::AgentChat
                    | PortalPage::Subscriptions
                    | PortalPage::Resources
                    | PortalPage::ResourceGroups
                    | PortalPage::StorageAccounts
                    | PortalPage::EntraUsers
            ) | Self::StorageAccount(_)
                | Self::EntraUser(_)
                | Self::EntraUserSection {
                    user: EntraUserSubject::Directory(_),
                    section: EntraUserSection::Overview
                        | EntraUserSection::DirectoryAttributes
                        | EntraUserSection::GroupOwnerships
                        | EntraUserSection::ApplicationOwnership
                        | EntraUserSection::ApplicationAssignments
                        | EntraUserSection::AzureRoleAssignments
                }
                | Self::Chat {
                    view: ChatView::Conversation
                        | ChatView::Drafts
                        | ChatView::History
                        | ChatView::Limits,
                    ..
                }
                | Self::AzureDevOpsOrganization {
                    view: PortalAzureDevOpsOrganizationView::Projects,
                    ..
                }
                | Self::AzureDevOpsProject {
                    view: PortalAzureDevOpsProjectView::Overview
                        | PortalAzureDevOpsProjectView::Repositories
                        | PortalAzureDevOpsProjectView::Groups
                        | PortalAzureDevOpsProjectView::Teams
                        | PortalAzureDevOpsProjectView::ServiceConnections
                        | PortalAzureDevOpsProjectView::AgentPools
                        | PortalAzureDevOpsProjectView::Pipelines
                        | PortalAzureDevOpsProjectView::TestPlans,
                    ..
                }
                | Self::Notebook { .. }
                | Self::AzureDevOpsWorkItem { .. }
                | Self::ResourceGroup(_)
                | Self::EntraGroup(_)
                | Self::EntraGroupSection {
                    section: EntraGroupSection::Members
                        | EntraGroupSection::Owners
                        | EntraGroupSection::RoleAssignments
                        | EntraGroupSection::AzureRoleAssignments
                        | EntraGroupSection::AuditLog
                        | EntraGroupSection::Overview,
                    ..
                }
                | Self::EntraGroupSelection { .. }
        )
    }
    pub(crate) fn devops_organization(&self) -> Option<&AzureDevOpsOrganizationUrl> {
        match self {
            Self::AzureDevOpsOrganization { organization, .. }
            | Self::AzureDevOpsProject { organization, .. }
            | Self::AzureDevOpsWorkItem { organization, .. }
            | Self::AzureDevOpsPipeline { organization, .. } => Some(organization),
            Self::AzureDevOpsPipelineRun(run) => Some(&run.organization),
            _ => None,
        }
    }

    /// Only these two routes are useful without an active account. No account
    /// information can be inferred from the tab title or previous CLI draft.
    pub(crate) fn portable_address(&self) -> Option<NavigationAddress> {
        Some(NavigationAddress::Portal(match self {
            Self::ResourceGroup(id) => PortalLocation::ResourceGroup {
                resource_group: id.clone(),
                tenant: None,
            },
            Self::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => PortalLocation::WorkItem {
                organization: organization.as_ref().clone(),
                project: (*project).into(),
                id: *id,
            },
            _ => return None,
        }))
    }

    pub(crate) fn navigation_address(
        &self,
        bearer: Option<AzureBearerAuthenticationSelection>,
        devops: Option<AzureDevOpsAuthSelection>,
    ) -> Option<NavigationAddress> {
        Some(match self {
            Self::Page(PortalPage::AgentChat) => NavigationAddress::Chats,
            Self::Chat { id, view } => NavigationAddress::Chat {
                chat: *id,
                view: match view {
                    ChatView::Conversation => ChatInspection::Conversation,
                    ChatView::Drafts => ChatInspection::Drafts,
                    ChatView::History => ChatInspection::ModelContext,
                    ChatView::Limits => ChatInspection::Limits,
                    ChatView::Settings | ChatView::Permissions => return None,
                },
            },
            Self::Page(PortalPage::Subscriptions) => NavigationAddress::Subscriptions {
                authentication: bearer?,
            },
            Self::Page(PortalPage::Resources) => NavigationAddress::Resources {
                authentication: bearer?,
            },
            Self::Page(PortalPage::ResourceGroups) => NavigationAddress::ResourceGroups {
                authentication: bearer?,
            },
            Self::Page(PortalPage::StorageAccounts) => NavigationAddress::StorageAccounts {
                authentication: bearer?,
            },
            Self::Page(PortalPage::EntraUsers) => NavigationAddress::Users {
                authentication: bearer?,
            },
            Self::StorageAccount(storage_account) => NavigationAddress::StorageAccount {
                storage_account: storage_account.clone(),
                authentication: bearer?,
            },
            Self::EntraUser(id) => NavigationAddress::User {
                user_id: *id,
                view: EntraUserInspection::Overview,
                authentication: bearer?,
            },
            Self::EntraUserSection {
                user: EntraUserSubject::Directory(id),
                section,
            } => NavigationAddress::User {
                user_id: *id,
                view: match section {
                    EntraUserSection::Overview => EntraUserInspection::Overview,
                    EntraUserSection::DirectoryAttributes => {
                        EntraUserInspection::DirectoryAttributes
                    }
                    EntraUserSection::GroupOwnerships => EntraUserInspection::GroupOwnerships,
                    EntraUserSection::ApplicationOwnership => {
                        EntraUserInspection::ApplicationOwnership
                    }
                    EntraUserSection::ApplicationAssignments => {
                        EntraUserInspection::ApplicationAssignments
                    }
                    EntraUserSection::AzureRoleAssignments => {
                        EntraUserInspection::AzureRoleAssignments
                    }
                    EntraUserSection::GroupMemberships
                    | EntraUserSection::AzureDevOpsPermissions => return None,
                },
                authentication: bearer?,
            },
            Self::AzureDevOpsOrganization {
                organization,
                view: PortalAzureDevOpsOrganizationView::Projects,
            } => NavigationAddress::Projects {
                organization: organization.as_ref().clone(),
                authentication: devops?,
            },
            Self::AzureDevOpsProject {
                organization,
                project,
                view,
            } => NavigationAddress::Project {
                organization: organization.as_ref().clone(),
                project: *project,
                authentication: devops?,
                view: match view {
                    PortalAzureDevOpsProjectView::Overview => ProjectInspection::Overview,
                    PortalAzureDevOpsProjectView::Repositories => ProjectInspection::Repositories,
                    PortalAzureDevOpsProjectView::Groups => ProjectInspection::Groups,
                    PortalAzureDevOpsProjectView::Teams => ProjectInspection::Teams,
                    PortalAzureDevOpsProjectView::ServiceConnections => {
                        ProjectInspection::ServiceConnections
                    }
                    PortalAzureDevOpsProjectView::AgentPools => ProjectInspection::AgentPools,
                    PortalAzureDevOpsProjectView::Pipelines => ProjectInspection::Pipelines,
                    PortalAzureDevOpsProjectView::TestPlans => ProjectInspection::TestPlans,
                    PortalAzureDevOpsProjectView::WorkItems => return None,
                },
            },
            Self::Page(PortalPage::Favorites) => NavigationAddress::Favorites,
            Self::Page(PortalPage::Notebooks) => NavigationAddress::Notebooks,
            Self::Notebook { id, view } => NavigationAddress::Notebook {
                notebook: *id,
                view: match view {
                    NotebookView::Editor => None,
                    NotebookView::Variables => Some(NotebookInspection::Variables),
                    NotebookView::History => Some(NotebookInspection::History),
                    NotebookView::Permissions => Some(NotebookInspection::Permissions),
                },
            },
            Self::Page(PortalPage::AzureDevOpsOrganizations) => NavigationAddress::Organizations,
            Self::AzureDevOpsWorkItem {
                organization,
                project,
                id,
            } => NavigationAddress::WorkItem {
                organization: organization.as_ref().clone(),
                project: *project,
                id: *id,
                authentication: devops?,
            },
            Self::ResourceGroup(resource_group) => NavigationAddress::ResourceGroup {
                resource_group: resource_group.clone(),
                authentication: bearer?,
            },
            Self::Page(PortalPage::EntraGroups) => NavigationAddress::Groups {
                authentication: bearer?,
            },
            Self::EntraGroupSection {
                group_id,
                section: EntraGroupSection::RoleAssignments,
            } => NavigationAddress::GroupRoles {
                group_id: *group_id,
                authentication: bearer?,
            },
            Self::EntraGroupSection {
                group_id,
                section: EntraGroupSection::AzureRoleAssignments,
            } => NavigationAddress::GroupAzureRoles {
                group_id: *group_id,
                authentication: bearer?,
            },
            Self::EntraGroupSection {
                group_id,
                section: EntraGroupSection::AuditLog,
            } => NavigationAddress::GroupAudit {
                group_id: *group_id,
                authentication: bearer?,
            },
            Self::EntraGroup(group_id)
            | Self::EntraGroupSection {
                group_id,
                section: EntraGroupSection::Overview,
            } => NavigationAddress::Group {
                group_id: *group_id,
                authentication: bearer?,
            },
            Self::EntraGroupSection {
                group_id,
                section: EntraGroupSection::Owners,
            } => NavigationAddress::Owners {
                group_id: *group_id,
                authentication: bearer?,
            },
            Self::EntraGroupSection {
                group_id,
                section: EntraGroupSection::Members,
            } => NavigationAddress::Members {
                group_id: *group_id,
                authentication: bearer?,
            },
            Self::EntraGroupSelection {
                group_ids,
                authentication,
            } => NavigationAddress::selection(group_ids.iter().copied(), *authentication).ok()?,
            _ => return None,
        })
    }

    pub(crate) fn from_navigation_address(address: &NavigationAddress) -> Result<Self> {
        Ok(match address {
            NavigationAddress::Portal(_) => {
                bail!("Choose an account to open this portal location");
            }

            NavigationAddress::Chats => Self::Page(PortalPage::AgentChat),
            NavigationAddress::Chat { chat, view } => Self::Chat {
                id: *chat,
                view: match view {
                    ChatInspection::Conversation => ChatView::Conversation,
                    ChatInspection::Drafts => ChatView::Drafts,
                    ChatInspection::ModelContext => ChatView::History,
                    ChatInspection::Limits => ChatView::Limits,
                },
            },
            NavigationAddress::Subscriptions { .. } => Self::Page(PortalPage::Subscriptions),
            NavigationAddress::Resources { .. } => Self::Page(PortalPage::Resources),
            NavigationAddress::ResourceGroups { .. } => Self::Page(PortalPage::ResourceGroups),
            NavigationAddress::StorageAccounts { .. } => Self::Page(PortalPage::StorageAccounts),
            NavigationAddress::Users { .. } => Self::Page(PortalPage::EntraUsers),
            NavigationAddress::StorageAccount {
                storage_account, ..
            } => Self::StorageAccount(storage_account.clone()),
            NavigationAddress::User {
                user_id,
                view: EntraUserInspection::Overview,
                ..
            } => Self::EntraUser(*user_id),
            NavigationAddress::User { user_id, view, .. } => Self::EntraUserSection {
                user: EntraUserSubject::Directory(*user_id),
                section: match view {
                    EntraUserInspection::Overview => EntraUserSection::Overview,
                    EntraUserInspection::DirectoryAttributes => {
                        EntraUserSection::DirectoryAttributes
                    }
                    EntraUserInspection::GroupOwnerships => EntraUserSection::GroupOwnerships,
                    EntraUserInspection::ApplicationOwnership => {
                        EntraUserSection::ApplicationOwnership
                    }
                    EntraUserInspection::ApplicationAssignments => {
                        EntraUserSection::ApplicationAssignments
                    }
                    EntraUserInspection::AzureRoleAssignments => {
                        EntraUserSection::AzureRoleAssignments
                    }
                },
            },
            NavigationAddress::Projects { organization, .. } => {
                PortalAzureDevOpsOrganizationView::Projects.target(organization)
            }
            NavigationAddress::Project {
                organization,
                project,
                view,
                ..
            } => match view {
                ProjectInspection::Overview => PortalAzureDevOpsProjectView::Overview,
                ProjectInspection::Repositories => PortalAzureDevOpsProjectView::Repositories,
                ProjectInspection::Groups => PortalAzureDevOpsProjectView::Groups,
                ProjectInspection::Teams => PortalAzureDevOpsProjectView::Teams,
                ProjectInspection::ServiceConnections => {
                    PortalAzureDevOpsProjectView::ServiceConnections
                }
                ProjectInspection::AgentPools => PortalAzureDevOpsProjectView::AgentPools,
                ProjectInspection::Pipelines => PortalAzureDevOpsProjectView::Pipelines,
                ProjectInspection::TestPlans => PortalAzureDevOpsProjectView::TestPlans,
            }
            .target(organization, *project),
            NavigationAddress::Favorites => Self::Page(PortalPage::Favorites),
            NavigationAddress::Notebooks => Self::Page(PortalPage::Notebooks),
            NavigationAddress::Notebook { notebook, view } => Self::Notebook {
                id: *notebook,
                view: match view {
                    Some(NotebookInspection::Variables) => NotebookView::Variables,
                    Some(NotebookInspection::History) => NotebookView::History,
                    Some(NotebookInspection::Permissions) => NotebookView::Permissions,
                    None => NotebookView::Editor,
                },
            },
            NavigationAddress::Organizations => Self::Page(PortalPage::AzureDevOpsOrganizations),
            NavigationAddress::WorkItem {
                organization,
                project,
                id,
                ..
            } => Self::AzureDevOpsWorkItem {
                organization: Box::new(organization.clone()),
                project: *project,
                id: *id,
            },
            NavigationAddress::ResourceGroup { resource_group, .. } => {
                Self::ResourceGroup(resource_group.clone())
            }
            NavigationAddress::Groups { .. } => Self::Page(PortalPage::EntraGroups),
            NavigationAddress::Group { group_id, .. } => Self::EntraGroup(*group_id),
            NavigationAddress::Owners { group_id, .. } => Self::EntraGroupSection {
                group_id: *group_id,
                section: EntraGroupSection::Owners,
            },
            NavigationAddress::Members { group_id, .. } => Self::EntraGroupSection {
                group_id: *group_id,
                section: EntraGroupSection::Members,
            },
            NavigationAddress::GroupRoles { group_id, .. } => Self::EntraGroupSection {
                group_id: *group_id,
                section: EntraGroupSection::RoleAssignments,
            },
            NavigationAddress::GroupAzureRoles { group_id, .. } => Self::EntraGroupSection {
                group_id: *group_id,
                section: EntraGroupSection::AzureRoleAssignments,
            },
            NavigationAddress::GroupAudit { group_id, .. } => Self::EntraGroupSection {
                group_id: *group_id,
                section: EntraGroupSection::AuditLog,
            },
            NavigationAddress::Selection {
                group_ids,
                authentication,
            } => Self::EntraGroupSelection {
                group_ids: group_ids.clone(),
                authentication: *authentication,
            },
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn favorite_native_addresses_keep_account_view_and_order_after_reopening() -> Result<()> {
        let account = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let tenant = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
        let id = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
        let bearer = format!("--tenant {tenant} --auth-source browser --account {account}");
        let mut work_items = Vec::new();
        for text in [
            "ct favorites list".to_owned(),
            "ct agent chat list".to_owned(),
            format!("ct agent chat show chat-{id}"),
            format!("ct agent chat draft list chat-{id}"),
            format!("ct agent chat transcript chat-{id}"),
            format!("ct agent chat limits show chat-{id}"),
            format!("ct az subscription list {bearer}"),
            format!("ct az resource list {bearer}"),
            format!("ct az resource-group list {bearer}"),
            format!("ct az storage account list {bearer}"),
            format!("ct az entra user list {bearer}"),
            format!(
                "ct az storage account show --storage-account /subscriptions/{id}/resourceGroups/review/providers/Microsoft.Storage/storageAccounts/syntheticstore {bearer}"
            ),
            format!("ct az entra user show {id} {bearer}"),
            format!("ct az entra user show {id} --deep {bearer}"),
            format!("ct az entra user owned-groups --user-id {id} {bearer}"),
            format!("ct az entra user owned-applications --user-id {id} {bearer}"),
            format!("ct az entra user application-assignments --user-id {id} {bearer}"),
            format!("ct az entra user azure-role-assignments --user-id {id} {bearer}"),
            format!("ct az devops project list --org example {bearer}"),
            format!(
                "ct az devops project show {id} --org example --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops repo list --project {id} --org example --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops project group list --project {id} --org example --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops project team list --project {id} --org example --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops service-endpoint list --project {id} --org example --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops agent pool entitlement list --project {id} --org example --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops build definition list --project {id} --org example --include-latest-builds --account {account} --auth-source pat"
            ),
            format!(
                "ct az devops test plan list --project {id} --org example --account {account} --auth-source pat"
            ),
            format!("ct az entra group role-assignments --group-id {id} {bearer}"),
            format!("ct az entra group azure-role-assignments --group-id {id} {bearer}"),
            format!("ct az entra group audit-log --group-id {id} {bearer}"),
            format!("ct az entra group selection --group-id {tenant} --group-id {id} {bearer}"),
            format!("ct az entra group member list --group-id {id} {bearer}"),
            format!(
                "ct az resource-group show --resource-group /subscriptions/{id}/resourceGroups/Review {bearer}"
            ),
            format!("ct notebook view --notebook {id} --view variables"),
            format!("ct az devops work-item show 42 --org example --project {id} {bearer}"),
            format!(
                "ct az devops work-item show 42 --org example --project {id} --account {account} --auth-source pat"
            ),
        ] {
            assert!(NavigationAddress::recognizes(&text), "{text}");
            let parsed = text
                .parse::<NavigationAddress>()
                .map_err(|e| eyre::eyre!("Failed to parse {text} · {e}"))?;
            let target = PortalTabTarget::from_navigation_address(&parsed)?;
            assert!(target.can_favorite(), "{text}");
            let auth = parsed.authentication();
            let bearer = match auth {
                Some(AzureDevOpsAuthSelection::Bearer(bearer)) => Some(bearer),
                _ => None,
            };
            let captured = target.navigation_address(bearer, auth).unwrap();
            assert_eq!(captured, parsed);
            assert_eq!(captured.text()?.parse::<NavigationAddress>()?, parsed);
            if matches!(parsed, NavigationAddress::WorkItem { .. }) {
                work_items.push((target, auth));
            }
        }
        assert_eq!(work_items[0].0, work_items[1].0);
        assert_ne!(work_items[0].1, work_items[1].1);
        Ok(())
    }
}
