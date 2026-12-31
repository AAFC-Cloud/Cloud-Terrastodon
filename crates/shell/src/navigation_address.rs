use crate::AgentChatThreadId;
use crate::ChatInspection;
use crate::EntraUserInspection;
use crate::FavoritesListArgs;
use crate::NotebookId;
use crate::NotebookInspection;
use crate::NotebookListArgs;
use crate::NotebookShowArgs;
use crate::NotebookViewArgs;
use crate::PortalLocation;
use crate::PortalTenantHint;
use crate::ProjectInspection;
use crate::agent_chat::AgentChatDraftListArgs;
use crate::agent_chat::AgentChatLimitsShowArgs;
use crate::agent_chat::AgentChatListArgs;
use crate::agent_chat::AgentChatShowArgs;
use crate::agent_chat::AgentChatTranscriptArgs;
use crate::format_shell_command;
use crate::navigation_account_required::NavigationAccountRequired;
use crate::resource_group_list_command::resource_group_list_command;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureStorageAccountId;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraUserArgument;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupAuditLogArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupAzureRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupListArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupSelectionArgs;
use cloud_terrastodon_azure_cli::entra::group::AzureEntraGroupShowArgs;
use cloud_terrastodon_azure_cli::entra::group::member::AzureEntraGroupMemberListArgs;
use cloud_terrastodon_azure_cli::entra::group::owner::AzureEntraGroupOwnerListArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserApplicationAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserAzureRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserListArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserOwnedApplicationsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserOwnedGroupsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserShowArgs;
use cloud_terrastodon_azure_cli::resource::AzureResourceListArgs;
use cloud_terrastodon_azure_cli::resource_group::AzureResourceGroupListArgs;
use cloud_terrastodon_azure_cli::resource_group::AzureResourceGroupShowArgs;
use cloud_terrastodon_azure_cli::storage::account::AzureStorageAccountListArgs;
use cloud_terrastodon_azure_cli::storage::account::AzureStorageAccountShowArgs;
use cloud_terrastodon_azure_cli::subscription::AzureSubscriptionListArgs;
use cloud_terrastodon_azure_devops_cli::agent::pool::entitlement::list::AzureDevOpsAgentPoolEntitlementListArgs;
use cloud_terrastodon_azure_devops_cli::build::definition::list::AzureDevOpsBuildDefinitionListArgs;
use cloud_terrastodon_azure_devops_cli::group::list::AzureDevOpsGroupListArgs;
use cloud_terrastodon_azure_devops_cli::project::list::AzureDevOpsProjectListArgs;
use cloud_terrastodon_azure_devops_cli::project::show::AzureDevOpsProjectShowArgs;
use cloud_terrastodon_azure_devops_cli::repo::list::AzureDevOpsRepoListArgs;
use cloud_terrastodon_azure_devops_cli::service_endpoint::list::AzureDevOpsServiceEndpointListArgs;
use cloud_terrastodon_azure_devops_cli::team::list::AzureDevOpsTeamListArgs;
use cloud_terrastodon_azure_devops_cli::test::plan::list::AzureDevOpsTestPlanListArgs;
use cloud_terrastodon_azure_devops_cli::work_item::show::AzureDevOpsWorkItemShowArgs;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::HashSet;
use std::str::FromStr;

/// The closed set of native, read-only destinations accepted by favorites.
/// A portable address stays portable until a user elects to pin its resolved scope.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[repr(u8)]
pub enum NavigationAddress {
    Portal(PortalLocation),
    Favorites,
    Notebooks,
    Notebook {
        notebook: NotebookId,
        view: Option<NotebookInspection>,
    },
    Chats,
    Chat {
        chat: AgentChatThreadId,
        view: ChatInspection,
    },
    Subscriptions {
        authentication: AzureBearerAuthenticationSelection,
    },
    Resources {
        authentication: AzureBearerAuthenticationSelection,
    },
    ResourceGroups {
        authentication: AzureBearerAuthenticationSelection,
    },
    StorageAccounts {
        authentication: AzureBearerAuthenticationSelection,
    },
    Users {
        authentication: AzureBearerAuthenticationSelection,
    },
    StorageAccount {
        storage_account: AzureStorageAccountId,
        authentication: AzureBearerAuthenticationSelection,
    },
    User {
        user_id: EntraUserId,
        view: EntraUserInspection,
        authentication: AzureBearerAuthenticationSelection,
    },
    Projects {
        organization: AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
    },
    Project {
        organization: AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        view: ProjectInspection,
        authentication: AzureDevOpsAuthSelection,
    },
    Organizations,
    WorkItem {
        organization: AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
        authentication: AzureDevOpsAuthSelection,
    },
    ResourceGroup {
        resource_group: AzureResourceGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    Groups {
        authentication: AzureBearerAuthenticationSelection,
    },
    Group {
        group_id: EntraGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    Members {
        group_id: EntraGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    Owners {
        group_id: EntraGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    GroupRoles {
        group_id: EntraGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    GroupAzureRoles {
        group_id: EntraGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    GroupAudit {
        group_id: EntraGroupId,
        authentication: AzureBearerAuthenticationSelection,
    },
    Selection {
        group_ids: Vec<EntraGroupId>,
        authentication: AzureBearerAuthenticationSelection,
    },
}

impl NavigationAddress {
    pub fn selection(
        group_ids: impl IntoIterator<Item = EntraGroupId>,
        authentication: AzureBearerAuthenticationSelection,
    ) -> Result<Self> {
        let mut seen = HashSet::new();
        let group_ids: Vec<_> = group_ids
            .into_iter()
            .filter(|id| seen.insert(*id))
            .collect();
        ensure!(!group_ids.is_empty(), "Select at least one group");
        Ok(Self::Selection {
            group_ids,
            authentication,
        })
    }

    /// Group blades can contribute their reviewed group to a prompt. Their
    /// member, role and audit inventories are never part of the capture.
    pub fn single_group(&self) -> Option<(EntraGroupId, AzureBearerAuthenticationSelection)> {
        match self {
            Self::Group {
                group_id,
                authentication,
            }
            | Self::GroupRoles {
                group_id,
                authentication,
            }
            | Self::GroupAzureRoles {
                group_id,
                authentication,
            }
            | Self::GroupAudit {
                group_id,
                authentication,
            }
            | Self::Members {
                group_id,
                authentication,
            }
            | Self::Owners {
                group_id,
                authentication,
            } => Some((*group_id, *authentication)),
            _ => None,
        }
    }

    /// Preserve selection order on disk. Match the same set checked in another order.
    pub fn identity(&self) -> Self {
        let mut address = self.clone();
        if let Self::Selection { group_ids, .. } = &mut address {
            group_ids.sort_unstable();
        }
        address
    }

    pub fn authentication(&self) -> Option<AzureDevOpsAuthSelection> {
        match self {
            Self::Projects { authentication, .. }
            | Self::Project { authentication, .. }
            | Self::WorkItem { authentication, .. } => Some(*authentication),
            Self::Subscriptions { authentication }
            | Self::Resources { authentication }
            | Self::ResourceGroups { authentication }
            | Self::StorageAccounts { authentication }
            | Self::Users { authentication }
            | Self::User { authentication, .. }
            | Self::StorageAccount { authentication, .. }
            | Self::ResourceGroup { authentication, .. }
            | Self::Group { authentication, .. }
            | Self::Groups { authentication }
            | Self::Members { authentication, .. }
            | Self::GroupRoles { authentication, .. }
            | Self::GroupAzureRoles { authentication, .. }
            | Self::GroupAudit { authentication, .. }
            | Self::Owners { authentication, .. }
            | Self::Selection { authentication, .. } => Some((*authentication).into()),
            _ => None,
        }
    }

    pub fn scope_label(&self) -> String {
        match self {
            Self::Portal(PortalLocation::ResourceGroup {
                tenant: Some(tenant),
                ..
            }) => format!("Choose account on open · {tenant}"),
            Self::Portal(_) => "Choose account on open".into(),
            _ => self
                .authentication()
                .map(|a| a.to_string())
                .unwrap_or_else(|| "This workspace".into()),
        }
    }

    /// Only expose a portal alternative for a lossless, supported resource route.
    pub fn portable(&self) -> Option<PortalLocation> {
        match self {
            Self::Portal(portal) => Some(portal.clone()),
            Self::WorkItem {
                organization,
                project,
                id,
                ..
            } => Some(PortalLocation::WorkItem {
                organization: organization.clone(),
                project: (*project).into(),
                id: *id,
            }),
            Self::ResourceGroup {
                resource_group,
                authentication,
            } => Some(PortalLocation::ResourceGroup {
                resource_group: resource_group.clone(),
                tenant: Some(PortalTenantHint::Id(authentication.tenant_id)),
            }),
            _ => None,
        }
    }

    /// Bind a portable link or explicitly repair a saved account. Callers verify
    /// catalogue membership, tenant hints and project names before applying it.
    pub fn with_scope(
        &self,
        scope: AzureDevOpsAuthSelection,
        project_id: Option<AzureDevOpsProjectId>,
    ) -> Result<Self> {
        let bearer = || match scope {
            AzureDevOpsAuthSelection::Bearer(bearer) => Ok(bearer),
            _ => Err(eyre!("Choose a tenant-bound Azure account")),
        };
        match self {
            Self::Portal(PortalLocation::WorkItem {
                organization,
                project,
                id,
            }) => {
                let project = match project {
                    AzureDevOpsProjectArgument::Id(id) => **id,
                    AzureDevOpsProjectArgument::Name(_) => project_id
                        .ok_or_else(|| eyre!("Resolve this project name to a project ID first"))?,
                };
                Ok(Self::WorkItem {
                    organization: organization.clone(),
                    project,
                    id: *id,
                    authentication: scope,
                })
            }
            Self::Portal(PortalLocation::ResourceGroup {
                resource_group,
                tenant,
            }) => {
                let authentication = bearer()?;
                if let Some(PortalTenantHint::Id(tenant)) = tenant {
                    ensure!(
                        authentication.tenant_id == *tenant,
                        "This link specifies another tenant"
                    );
                }
                Ok(Self::ResourceGroup {
                    resource_group: resource_group.clone(),
                    authentication,
                })
            }
            _ => {
                let mut address = self.clone();
                match &mut address {
                    Self::Projects { authentication, .. }
                    | Self::Project { authentication, .. }
                    | Self::WorkItem { authentication, .. } => *authentication = scope,
                    Self::Subscriptions { authentication }
                    | Self::Resources { authentication }
                    | Self::ResourceGroups { authentication }
                    | Self::StorageAccounts { authentication }
                    | Self::Users { authentication }
                    | Self::User { authentication, .. }
                    | Self::StorageAccount { authentication, .. }
                    | Self::ResourceGroup { authentication, .. }
                    | Self::Groups { authentication }
                    | Self::Group { authentication, .. }
                    | Self::Members { authentication, .. }
                    | Self::GroupRoles { authentication, .. }
                    | Self::GroupAzureRoles { authentication, .. }
                    | Self::GroupAudit { authentication, .. }
                    | Self::Owners { authentication, .. }
                    | Self::Selection { authentication, .. } => *authentication = bearer()?,
                    _ => {
                        bail!("This location has no account");
                    }
                }
                Ok(address)
            }
        }
    }

    pub fn organization(&self) -> Option<&AzureDevOpsOrganizationUrl> {
        match self {
            Self::Project { organization, .. }
            | Self::Projects { organization, .. }
            | Self::WorkItem { organization, .. }
            | Self::Portal(PortalLocation::WorkItem { organization, .. }) => Some(organization),
            _ => None,
        }
    }

    pub fn text(&self) -> Result<String> {
        match self {
            Self::Portal(portal) => Ok(portal.to_string()),
            Self::Chats => {
                format_shell_command("ct agent chat list".to_owned(), &AgentChatListArgs {})
            }
            Self::Chat { chat, view } => view.command(*chat),
            Self::Projects {
                organization,
                authentication,
            } => format_shell_command(
                "ct az devops project list".to_owned(),
                &AzureDevOpsProjectListArgs {
                    organization: organization.clone(),
                    authentication: (*authentication).into(),
                    no_cache: false,
                },
            ),
            Self::Project {
                organization,
                project,
                view,
                authentication,
            } => view.command(organization, *project, *authentication),
            Self::Subscriptions { authentication } => {
                let authentication = AzureAuthenticationArgs::from(*authentication);
                format_shell_command(
                    "ct az subscription list".to_owned(),
                    &AzureSubscriptionListArgs {
                        tenant: authentication.tenant,
                        account: authentication.account,
                        auth_source: authentication.auth_source,
                    },
                )
            }
            Self::Resources { authentication } => format_shell_command(
                "ct az resource list".to_owned(),
                &AzureResourceListArgs {
                    authentication: (*authentication).into(),
                },
            ),
            Self::ResourceGroups { authentication } => {
                resource_group_list_command((*authentication).into())
            }
            Self::StorageAccounts { authentication } => format_shell_command(
                "ct az storage account list".to_owned(),
                &AzureStorageAccountListArgs {
                    authentication: (*authentication).into(),
                    no_cache: false,
                },
            ),
            Self::Users { authentication } => format_shell_command(
                "ct az entra user list".to_owned(),
                &AzureEntraUserListArgs {
                    authentication: (*authentication).into(),
                    no_cache: false,
                },
            ),
            Self::StorageAccount {
                storage_account,
                authentication,
            } => format_shell_command(
                "ct az storage account show".to_owned(),
                &AzureStorageAccountShowArgs {
                    storage_account: storage_account.clone(),
                    authentication: (*authentication).into(),
                    no_cache: false,
                },
            ),
            Self::User {
                user_id,
                view,
                authentication,
            } => view.command(*user_id, *authentication),
            Self::Organizations => Ok("ct az devops org list".to_owned()),
            Self::Favorites => format_shell_command(
                "ct favorites list".to_owned(),
                &FavoritesListArgs {
                    folder: None,
                    search: None,
                },
            ),
            Self::Notebooks => {
                format_shell_command("ct notebook list".to_owned(), &NotebookListArgs {})
            }
            Self::Notebook {
                notebook,
                view: None,
            } => format_shell_command(
                "ct notebook show".to_owned(),
                &NotebookShowArgs {
                    notebook: Some(*notebook),
                    revision: None,
                },
            ),
            Self::Notebook {
                notebook,
                view: Some(view),
            } => format_shell_command(
                "ct notebook view".to_owned(),
                &NotebookViewArgs {
                    notebook: *notebook,
                    view: *view,
                },
            ),
            Self::WorkItem {
                organization,
                project,
                id,
                authentication,
            } => format_shell_command(
                "ct az devops work-item show".to_owned(),
                &AzureDevOpsWorkItemShowArgs {
                    organization: organization.clone(),
                    project: (*project).into(),
                    id: *id,
                    authentication: (*authentication).into(),
                    as_of: None,
                    fields: None,
                    expand: AzureDevOpsWorkItemExpand::All,
                    no_cache: false,
                },
            ),
            Self::ResourceGroup {
                resource_group,
                authentication,
            } => format_shell_command(
                "ct az resource-group show".to_owned(),
                &AzureResourceGroupShowArgs {
                    resource_group: resource_group.clone(),
                    authentication: (*authentication).into(),
                    no_cache: false,
                },
            ),
            Self::GroupRoles {
                group_id,
                authentication,
            } => format_shell_command(
                "ct az entra group role-assignments".to_owned(),
                &AzureEntraGroupRoleAssignmentsArgs {
                    authentication: (*authentication).into(),
                    group_id: *group_id,
                    no_cache: false,
                },
            ),
            Self::GroupAzureRoles {
                group_id,
                authentication,
            } => format_shell_command(
                "ct az entra group azure-role-assignments".to_owned(),
                &AzureEntraGroupAzureRoleAssignmentsArgs {
                    authentication: (*authentication).into(),
                    group_id: *group_id,
                    no_cache: false,
                },
            ),
            Self::GroupAudit {
                group_id,
                authentication,
            } => format_shell_command(
                "ct az entra group audit-log".to_owned(),
                &AzureEntraGroupAuditLogArgs {
                    authentication: (*authentication).into(),
                    group_id: *group_id,
                    no_cache: false,
                },
            ),
            Self::Groups { authentication } => format_shell_command(
                "ct az entra group list".to_owned(),
                &AzureEntraGroupListArgs {
                    authentication: (*authentication).into(),
                    for_member: None,
                    no_cache: false,
                },
            ),
            Self::Group {
                group_id,
                authentication,
            } => format_shell_command(
                "ct az entra group show".to_owned(),
                &AzureEntraGroupShowArgs {
                    authentication: (*authentication).into(),
                    group_id: vec![group_id.to_string()],
                    no_cache: false,
                },
            ),
            Self::Members {
                group_id,
                authentication,
            } => format_shell_command(
                "ct az entra group member list".to_owned(),
                &AzureEntraGroupMemberListArgs {
                    authentication: (*authentication).into(),
                    group_id: *group_id,
                    no_cache: false,
                },
            ),
            Self::Owners {
                group_id,
                authentication,
            } => format_shell_command(
                "ct az entra group owner list".to_owned(),
                &AzureEntraGroupOwnerListArgs {
                    authentication: (*authentication).into(),
                    group_id: *group_id,
                    no_cache: false,
                },
            ),
            Self::Selection {
                group_ids,
                authentication,
            } => format_shell_command(
                "ct az entra group selection".to_owned(),
                &AzureEntraGroupSelectionArgs {
                    authentication: (*authentication).into(),
                    group_id: group_ids.clone(),
                    no_cache: false,
                },
            ),
        }
    }

    /// Validate persisted fields through the same syntax and semantics as pasted text.
    pub fn validated_text(&self) -> Result<String> {
        let text = self.text()?;
        ensure!(
            text.parse::<Self>()? == *self,
            "The address cannot reproduce this location"
        );
        Ok(text)
    }

    /// Reserve only supported navigation leaves and URL-like input in the ordinary omnibar.
    pub fn recognizes(text: &str) -> bool {
        let mut words = text.split_whitespace();
        let Some(first) = words.next() else {
            return false;
        };
        if first.contains("://") || first.to_ascii_lowercase().starts_with("https:") {
            return true;
        }
        if first != "ct" {
            return false;
        }
        matches!(
            words.take(6).collect::<Vec<_>>().as_slice(),
            ["favorites" | "favourites" | "bookmarks", "list", ..]
                | ["notebook", "show" | "view" | "list", ..]
                | ["az", "devops", "org", "list", ..]
                | ["az", "devops", "work-item", "show", ..]
                | ["az", "resource-group", "show", ..]
                | [
                    "az",
                    "entra",
                    "group",
                    "show"
                        | "selection"
                        | "list"
                        | "role-assignments"
                        | "azure-role-assignments"
                        | "audit-log",
                    ..
                ]
                | ["az", "entra", "group", "member" | "owner", "list", ..]
                | ["az", "devops", "project", "list", ..]
                | ["az", "storage", "account", "show", ..]
                | ["az", "entra", "user", "show", ..]
                | ["agent", "chat", "list", ..]
                | ["az", "subscription", "list", ..]
                | ["az", "resource", "list", ..]
                | ["az", "resource-group", "list", ..]
                | ["az", "storage", "account", "list", ..]
                | ["az", "entra", "user", "list", ..]
                | ["az", "entra", "user", "owned-groups", ..]
                | ["az", "entra", "user", "owned-applications", ..]
                | ["az", "entra", "user", "application-assignments", ..]
                | ["az", "entra", "user", "azure-role-assignments", ..]
                | ["agent", "chat", "show", ..]
                | ["agent", "chat", "draft", "list", ..]
                | ["agent", "chat", "transcript", ..]
                | ["agent", "chat", "limits", "show", ..]
                | ["az", "devops", "project", "show", ..]
                | ["az", "devops", "repo", "list", ..]
                | ["az", "devops", "project", "group", "list", ..]
                | ["az", "devops", "project", "team", "list", ..]
                | ["az", "devops", "service-endpoint", "list", ..]
                | ["az", "devops", "agent", "pool", "entitlement", "list", ..]
                | ["az", "devops", "build", "definition", "list", ..]
                | ["az", "devops", "test", "plan", "list", ..]
        )
    }

    /// The caller supplies only a local alias lookup. No command dispatch, account
    /// discovery, network operation or ambient defaults participate in parsing.
    pub fn parse_with(
        text: &str,
        resolve_alias: impl Fn(
            &CloudTerrastodonAccountArgument,
            CloudTerrastodonAccountNamespace,
            AuthSource,
        ) -> Result<CloudTerrastodonAccountId>,
    ) -> Result<Self> {
        let text = text.trim();
        ensure!(
            !text.contains(['\n', '\r', '\0']),
            "Enter a single location"
        );
        if text
            .split_whitespace()
            .next()
            .is_some_and(|word| word.contains("://"))
        {
            return Ok(Self::Portal(text.parse()?));
        }
        let args = ShellTokenStream::new(text)
            .map(|token| match token? {
                ShellToken::Literal(arg)
                    if !arg.contains(['$', '`']) && arg != "-" && arg != "&&" && arg != "--" =>
                {
                    Ok(arg)
                }
                _ => {
                    bail!("Only one literal, read-only address is allowed");
                }
            })
            .collect::<Result<Vec<_>>>()?;
        let words: Vec<_> = args.iter().map(String::as_str).collect();
        let account =
            |value: Option<CloudTerrastodonAccountArgument>, namespace, source| match value {
                Some(CloudTerrastodonAccountArgument::Id(id)) => Ok(id),
                Some(alias) => resolve_alias(&alias, namespace, source),
                None => {
                    bail!("Specify --account with a stable account ID");
                }
            };
        let bearer = |args: AzureAuthenticationArgs| -> Result<AzureBearerAuthenticationSelection> {
            let Some(AzureTenantArgument::Id(id)) = args.tenant else {
                bail!("Specify --tenant with a tenant ID");
            };
            let auth_source = args.auth_source.try_into()?;
            Ok(AzureBearerAuthenticationSelection {
                account_id: account(
                    args.account,
                    CloudTerrastodonAccountNamespace::Entra { tenant_id: *id },
                    args.auth_source,
                )?,
                tenant_id: *id,
                auth_source,
            })
        };
        let devops = |organization: &AzureDevOpsOrganizationUrl,
                      args: AzureDevOpsAuthenticationArgs|
         -> Result<AzureDevOpsAuthSelection> {
            if matches!(args.auth_source, AuthSource::PersonalAccessToken) {
                ensure!(
                    args.tenant.is_none(),
                    "PAT addresses cannot include a bearer tenant"
                );
                Ok(AzureDevOpsAuthSelection::PersonalAccessToken {
                    account_id: account(
                        args.account,
                        CloudTerrastodonAccountNamespace::AzureDevOps {
                            organization: organization.clone(),
                        },
                        args.auth_source,
                    )?,
                })
            } else {
                Ok(bearer(AzureAuthenticationArgs {
                    account: args.account,
                    tenant: args.tenant,
                    auth_source: args.auth_source,
                })?
                .into())
            }
        };
        let project = |organization: AzureDevOpsOrganizationUrl,
                       project: AzureDevOpsProjectArgument<'static>,
                       authentication: AzureDevOpsAuthenticationArgs,
                       no_cache: bool,
                       view: ProjectInspection|
         -> Result<Self> {
            ensure!(!no_cache, "Use Refresh on the destination page");
            PortalLocation::validate_organization(&organization)?;
            let AzureDevOpsProjectArgument::Id(project) = project else {
                bail!("Use a project UUID");
            };
            Ok(Self::Project {
                authentication: devops(&organization, authentication)?,
                organization,
                project: *project,
                view,
            })
        };
        // Never include the submitted text in diagnostics. It may contain a secret.
        macro_rules! parse {
            ($ty:ty, $args:expr) => {
                figue::from_slice::<$ty>($args)
                    .into_result()
                    .map_err(|_| eyre!("Invalid or unsupported arguments for this location"))?
                    .get()
            };
        }
        Ok(match words.as_slice() {
            ["ct", "agent", "chat", "list"] => Self::Chats,
            ["ct", "agent", "chat", "show", rest @ ..] => {
                let args = parse!(AgentChatShowArgs, rest);
                ensure!(
                    args.revision.is_none(),
                    "Only the current chat view can be bookmarked"
                );
                Self::Chat {
                    chat: args.chat_id,
                    view: ChatInspection::Conversation,
                }
            }
            ["ct", "agent", "chat", "draft", "list", rest @ ..] => {
                let args = parse!(AgentChatDraftListArgs, rest);
                Self::Chat {
                    chat: args.chat_id,
                    view: ChatInspection::Drafts,
                }
            }
            ["ct", "agent", "chat", "transcript", rest @ ..] => {
                let args = parse!(AgentChatTranscriptArgs, rest);
                ensure!(
                    args.revision.is_none()
                        && args.mode.is_none()
                        && args.message.is_empty()
                        && !args.request
                        && !args.omit_tools,
                    "Only the current chat view can be bookmarked"
                );
                Self::Chat {
                    chat: args.chat_id,
                    view: ChatInspection::ModelContext,
                }
            }
            ["ct", "agent", "chat", "limits", "show", rest @ ..] => {
                let args = parse!(AgentChatLimitsShowArgs, rest);
                ensure!(
                    args.draft.is_none(),
                    "Only the current chat view can be bookmarked"
                );
                Self::Chat {
                    chat: args.chat_id,
                    view: ChatInspection::Limits,
                }
            }
            ["ct", "az", "subscription", "list", rest @ ..] => {
                let args = parse!(AzureSubscriptionListArgs, rest);
                Self::Subscriptions {
                    authentication: bearer(AzureAuthenticationArgs {
                        tenant: args.tenant,
                        account: args.account,
                        auth_source: args.auth_source,
                    })?,
                }
            }
            ["ct", "az", "resource", "list", rest @ ..] => {
                let args = parse!(AzureResourceListArgs, rest);
                Self::Resources {
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "resource-group", "list", rest @ ..] => {
                let args = parse!(AzureResourceGroupListArgs, rest);
                Self::ResourceGroups {
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "storage", "account", "list", rest @ ..] => {
                let args = parse!(AzureStorageAccountListArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::StorageAccounts {
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "user", "list", rest @ ..] => {
                let args = parse!(AzureEntraUserListArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::Users {
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "storage", "account", "show", rest @ ..] => {
                let args = parse!(AzureStorageAccountShowArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::StorageAccount {
                    storage_account: args.storage_account,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "user", "show", rest @ ..] => {
                let args = parse!(AzureEntraUserShowArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                let EntraUserArgument::ObjectId(id) = args.user else {
                    bail!("Use a user object ID");
                };
                Self::User {
                    user_id: *id,
                    view: if args.deep {
                        EntraUserInspection::DirectoryAttributes
                    } else {
                        EntraUserInspection::Overview
                    },
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "user", "owned-groups", rest @ ..] => {
                let args = parse!(AzureEntraUserOwnedGroupsArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::User {
                    user_id: args.user_id,
                    view: EntraUserInspection::GroupOwnerships,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "user", "owned-applications", rest @ ..] => {
                let args = parse!(AzureEntraUserOwnedApplicationsArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::User {
                    user_id: args.user_id,
                    view: EntraUserInspection::ApplicationOwnership,
                    authentication: bearer(args.authentication)?,
                }
            }
            [
                "ct",
                "az",
                "entra",
                "user",
                "application-assignments",
                rest @ ..,
            ] => {
                let args = parse!(AzureEntraUserApplicationAssignmentsArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::User {
                    user_id: args.user_id,
                    view: EntraUserInspection::ApplicationAssignments,
                    authentication: bearer(args.authentication)?,
                }
            }
            [
                "ct",
                "az",
                "entra",
                "user",
                "azure-role-assignments",
                rest @ ..,
            ] => {
                let args = parse!(AzureEntraUserAzureRoleAssignmentsArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::User {
                    user_id: args.user_id,
                    view: EntraUserInspection::AzureRoleAssignments,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "devops", "project", "list", rest @ ..] => {
                let args = parse!(AzureDevOpsProjectListArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                PortalLocation::validate_organization(&args.organization)?;
                Self::Projects {
                    authentication: devops(&args.organization, args.authentication)?,
                    organization: args.organization,
                }
            }
            ["ct", "az", "devops", "project", "show", rest @ ..] => {
                let args = parse!(AzureDevOpsProjectShowArgs, rest);
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::Overview,
                )?
            }
            ["ct", "az", "devops", "repo", "list", rest @ ..] => {
                let args = parse!(AzureDevOpsRepoListArgs, rest);
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::Repositories,
                )?
            }
            ["ct", "az", "devops", "project", "group", "list", rest @ ..] => {
                let args = parse!(AzureDevOpsGroupListArgs, rest);
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::Groups,
                )?
            }
            ["ct", "az", "devops", "project", "team", "list", rest @ ..] => {
                let args = parse!(AzureDevOpsTeamListArgs, rest);
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::Teams,
                )?
            }
            ["ct", "az", "devops", "service-endpoint", "list", rest @ ..] => {
                let args = parse!(AzureDevOpsServiceEndpointListArgs, rest);
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::ServiceConnections,
                )?
            }
            [
                "ct",
                "az",
                "devops",
                "agent",
                "pool",
                "entitlement",
                "list",
                rest @ ..,
            ] => {
                let args = parse!(AzureDevOpsAgentPoolEntitlementListArgs, rest);
                ensure!(
                    args.pool.is_none(),
                    "Use the unfiltered inventory for this view"
                );
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::AgentPools,
                )?
            }
            [
                "ct",
                "az",
                "devops",
                "build",
                "definition",
                "list",
                rest @ ..,
            ] => {
                let args = parse!(AzureDevOpsBuildDefinitionListArgs, rest);
                ensure!(
                    args.name.is_none() && args.path.is_none() && args.include_latest_builds,
                    "Use the unfiltered inventory for this view"
                );
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::Pipelines,
                )?
            }
            ["ct", "az", "devops", "test", "plan", "list", rest @ ..] => {
                let args = parse!(AzureDevOpsTestPlanListArgs, rest);
                project(
                    args.organization,
                    args.project,
                    args.authentication,
                    args.no_cache,
                    ProjectInspection::TestPlans,
                )?
            }

            ["ct", "favorites" | "favourites" | "bookmarks", "list"] => Self::Favorites,
            ["ct", "notebook", "list"] => Self::Notebooks,
            ["ct", "notebook", "show", rest @ ..] => {
                let args = parse!(NotebookShowArgs, rest);
                ensure!(
                    args.revision.is_none(),
                    "Historical revisions cannot be bookmarked"
                );
                Self::Notebook {
                    notebook: args.notebook.ok_or_else(|| eyre!("Specify --notebook"))?,
                    view: None,
                }
            }
            ["ct", "notebook", "view", rest @ ..] => {
                let args = parse!(NotebookViewArgs, rest);
                Self::Notebook {
                    notebook: args.notebook,
                    view: Some(args.view),
                }
            }
            ["ct", "az", "devops", "org", "list"] => Self::Organizations,
            ["ct", "az", "devops", "work-item", "show", rest @ ..] => {
                let args = parse!(AzureDevOpsWorkItemShowArgs, rest);
                ensure!(
                    !args.no_cache
                        && args.as_of.is_none()
                        && args.fields.is_none()
                        && matches!(args.expand, AzureDevOpsWorkItemExpand::All),
                    "Only current, complete work items can be opened"
                );
                PortalLocation::validate_organization(&args.organization)?;
                let AzureDevOpsProjectArgument::Id(project) = args.project else {
                    bail!("Use the project UUID or open the portal URL to resolve a name");
                };
                Self::WorkItem {
                    authentication: devops(&args.organization, args.authentication)?,
                    organization: args.organization,
                    project: *project,
                    id: args.id,
                }
            }
            ["ct", "az", "resource-group", "show", rest @ ..] => {
                let args = parse!(AzureResourceGroupShowArgs, rest);
                ensure!(
                    !args.no_cache,
                    "Cache controls cannot be saved as a location"
                );
                Self::ResourceGroup {
                    resource_group: args.resource_group,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "list", rest @ ..] => {
                let args = parse!(AzureEntraGroupListArgs, rest);
                ensure!(
                    args.for_member.is_none() && !args.no_cache,
                    "Only the unfiltered group inventory can be saved"
                );
                Self::Groups {
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "role-assignments", rest @ ..] => {
                let args = parse!(AzureEntraGroupRoleAssignmentsArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::GroupRoles {
                    group_id: args.group_id,
                    authentication: bearer(args.authentication)?,
                }
            }
            [
                "ct",
                "az",
                "entra",
                "group",
                "azure-role-assignments",
                rest @ ..,
            ] => {
                let args = parse!(AzureEntraGroupAzureRoleAssignmentsArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::GroupAzureRoles {
                    group_id: args.group_id,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "audit-log", rest @ ..] => {
                let args = parse!(AzureEntraGroupAuditLogArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::GroupAudit {
                    group_id: args.group_id,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "show", rest @ ..] => {
                let args = parse!(AzureEntraGroupShowArgs, rest);
                ensure!(
                    !args.no_cache && args.group_id.len() == 1,
                    "Specify one group or use group selection"
                );
                Self::Group {
                    group_id: args.group_id[0].parse()?,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "member", "list", rest @ ..] => {
                let args = parse!(AzureEntraGroupMemberListArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::Members {
                    group_id: args.group_id,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "owner", "list", rest @ ..] => {
                let args = parse!(AzureEntraGroupOwnerListArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::Owners {
                    group_id: args.group_id,
                    authentication: bearer(args.authentication)?,
                }
            }
            ["ct", "az", "entra", "group", "selection", rest @ ..] => {
                let args = parse!(AzureEntraGroupSelectionArgs, rest);
                ensure!(!args.no_cache, "Use Refresh on the destination page");
                Self::selection(args.group_id, bearer(args.authentication)?)?
            }
            _ => {
                bail!("Unsupported location. Use a native CLI address or a supported portal URL.");
            }
        })
    }
}

impl FromStr for NavigationAddress {
    type Err = eyre::Report;
    fn from_str(text: &str) -> Result<Self> {
        Self::parse_with(text, |_, _, _| Err(NavigationAccountRequired.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    const B: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    const C: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    const D: &str = "dddddddd-dddd-4ddd-8ddd-dddddddddddd";

    #[test]
    fn allowed_cli_addresses_round_trip_through_figue() -> Result<()> {
        let bearer = format!("--account {A} --tenant {B} --auth-source browser");
        for text in [
            "ct favorites list".to_owned(),
            "ct notebook list".to_owned(),
            "ct az devops org list".to_owned(),
            format!("ct notebook show --notebook {D}"),
            format!("ct notebook view --notebook {D} --view variables"),
            format!("ct notebook view --notebook {D} --view history"),
            format!("ct notebook view --notebook {D} --view permissions"),
            format!("ct az entra group list {bearer}"),
            format!("ct az entra group show --group-id {C} {bearer}"),
            format!("ct az entra group selection --group-id {C} --group-id {D} {bearer}"),
            format!("ct az entra group owner list --group-id {D} {bearer}"),
            format!("ct az entra group member list --group-id {D} {bearer}"),
            format!(
                "ct az resource-group show --resource-group '/subscriptions/{C}/resourceGroups/Review(East)' {bearer}"
            ),
            format!("ct az devops work-item show 42 --org example --project {D} {bearer}"),
            format!(
                "ct az devops work-item show 42 --org example --project {D} --account {A} --auth-source pat"
            ),
        ] {
            assert!(NavigationAddress::recognizes(&text));
            let value = text
                .parse::<NavigationAddress>()
                .map_err(|error| eyre!("{text} failed with {error:?}"))?;
            let rendered = value.text()?;
            assert_eq!(
                rendered
                    .parse::<NavigationAddress>()
                    .map_err(|error| eyre!("{rendered} failed with {error:?}"))?,
                value
            );
            let json = facet_json::to_string(&value)?;
            assert_eq!(facet_json::from_str::<NavigationAddress>(&json)?, value);
            if let Some(portal) = value.portable() {
                assert_eq!(portal.to_string().parse::<PortalLocation>()?, portal);
            }
        }
        Ok(())
    }
    #[test]
    fn portable_locations_round_trip_names_and_hints() -> Result<()> {
        for url in [
            "https://dev.azure.com/example/Project%20One/_workitems/edit/42".to_owned(),
            "https://devops.example.test:8443/tfs/My%20Collection/Platform/_workitems/edit/42"
                .to_owned(),
            format!(
                "https://portal.azure.com/#@{A}/resource/subscriptions/{B}/resourceGroups/Review%28East%29/overview"
            ),
            format!(
                "https://portal.azure.com/#resource/subscriptions/{C}/resourceGroups/%C3%89quipe/overview"
            ),
            format!(
                "https://portal.azure.com/#@tenant.example/resource/subscriptions/{B}/resourceGroups/Review/overview"
            ),
        ] {
            let address: NavigationAddress = url.parse()?;
            assert!(address.authentication().is_none());
            assert_eq!(address.validated_text()?, url);
        }
        Ok(())
    }

    #[test]
    fn strict_locations_reject_other_operations_and_scope_loss() {
        for text in [
            "ct notebook list | var set x",
            "ct notebook list; ct notebook list",
            "ct notebook list && ct notebook list",
            "ct notebook list --watch",
            "ct notebook show",
            "ct notebook cell run",
            "ct az entra group list",
            "ct az entra group show --group-id -",
            "ct notebook list $x",
            "ct notebook list $(cmd)",
            "ct az entra group selection --group-id $0.id",
            ">ct notebook list",
            "ct://notebook",
            "https://dev.azure.com.example.com/o/p/_workitems/edit/42",
            "https://dev.azure.com:123/o/p/_workitems/edit/42",
            "https://dev.azure.com/o/%zz/_workitems/edit/42",
            "https://dev.azure.com/o/../p/_workitems/edit/42",
            "https://dev.azure.com/o/p%2Fq/_workitems/edit/42",
            "http://dev.azure.com/o/p/_workitems/edit/42",
            "https://user:password@dev.azure.com/o/p/_workitems/edit/42",
            "https://dev.azure.com/o/p/_workitems/edit/42?token=secret",
            "https://dev.azure.com/o/p/_workitems/edit/42#token=secret",
            "https://portal.azure.com/#resource/subscriptions/invalid/resourceGroups/name/overview",
            &format!(
                "ct az devops work-item show 42 --org o --project {D} --tenant {A} --account {B} --auth-source pat"
            ),
            &format!("ct az entra group list --account {A} --tenant {B} --auth-source auto"),
        ] {
            assert!(text.parse::<NavigationAddress>().is_err(), "{text}");
        }
    }

    #[test]
    fn aliases_pin_once_and_selection_identity_preserves_saved_order() -> Result<()> {
        let address = NavigationAddress::parse_with(
            &format!(
                "ct az entra group selection --group-id {D} --group-id {D} --group-id {C} --account team --auth-source browser --tenant {B}"
            ),
            |_, namespace, source| {
                assert_eq!(
                    namespace,
                    CloudTerrastodonAccountNamespace::Entra {
                        tenant_id: B.parse()?
                    }
                );
                assert_eq!(source, AuthSource::Browser);
                A.parse()
            },
        )?;
        assert!(address.text()?.contains(A));
        assert!(!address.text()?.contains("team"));
        let NavigationAddress::Selection {
            group_ids,
            authentication,
        } = &address
        else {
            bail!("selection expected");
        };
        assert_eq!(group_ids, &vec![D.parse()?, C.parse()?]);
        assert_eq!(
            address.identity(),
            NavigationAddress::selection([C.parse()?, D.parse()?], *authentication)?
        );
        assert_ne!(
            NavigationAddress::selection([C.parse()?], *authentication)?,
            NavigationAddress::Group {
                group_id: C.parse()?,
                authentication: *authentication
            }
        );
        Ok(())
    }
}
