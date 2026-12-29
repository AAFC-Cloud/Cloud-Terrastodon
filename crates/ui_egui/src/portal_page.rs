use cloud_terrastodon_azure::ResourceType;
use facet::Facet;

/// A destination in the GUI's service navigation. Resource destinations share
/// the inventory view while keeping their service filter explicit.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[repr(u8)]
pub enum PortalPage {
    Home,
    Resources,
    Subscriptions,
    ResourceGroups,
    ManagementGroups,
    StorageAccounts,
    ContainerRegistries,
    KeyVaults,
    Entra,
    EntraUsers,
    EntraGroups,
    // The former global Projects page restores as the organization list.
    #[facet(alias = "AzureDevOpsProjects")]
    AzureDevOpsOrganizations,
    Accounts,
    AzureTenants,
    StartingPoints,
    SelectedItems,
    WorkDirs,
    Mods,
    FileDrop,
    Logs,
    About,
    Theme,
    ChatTheme,
    History,
    Tags,
    EntraAppRegistrations,
    BackgroundWork,
    Auditing,
    AzureDevOpsAudit,
    StorageAccountAudit,
    Pim,
    PimEntraRoles,
    PimAzureResources,
    HelixServers,
    EntraMyUser,
    #[facet(alias = "Shell", alias = "ShellVariables")]
    Notebooks,
    AgentChatModels,
    AgentChatTools,
    DemoMode,
    ShellCommands,
    Registry,
    AgentChatPrompt,
    NotebookExamples,
    AgentChat,
    Excalidraw,
}

impl PortalPage {
    /// Every [`PortalPage`] variant, used by layout regression tests to verify all pages
    /// obey structural margin and resource-navigation invariants.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 45] = [
        Self::Home,
        Self::Resources,
        Self::Subscriptions,
        Self::ResourceGroups,
        Self::ManagementGroups,
        Self::StorageAccounts,
        Self::ContainerRegistries,
        Self::KeyVaults,
        Self::Entra,
        Self::EntraUsers,
        Self::EntraGroups,
        Self::AzureDevOpsOrganizations,
        Self::Accounts,
        Self::AzureTenants,
        Self::StartingPoints,
        Self::SelectedItems,
        Self::WorkDirs,
        Self::Mods,
        Self::FileDrop,
        Self::Logs,
        Self::About,
        Self::Theme,
        Self::ChatTheme,
        Self::History,
        Self::Tags,
        Self::EntraAppRegistrations,
        Self::BackgroundWork,
        Self::Auditing,
        Self::AzureDevOpsAudit,
        Self::StorageAccountAudit,
        Self::Pim,
        Self::PimEntraRoles,
        Self::PimAzureResources,
        Self::HelixServers,
        Self::EntraMyUser,
        Self::Notebooks,
        Self::AgentChatModels,
        Self::AgentChatTools,
        Self::DemoMode,
        Self::ShellCommands,
        Self::Registry,
        Self::AgentChatPrompt,
        Self::NotebookExamples,
        Self::AgentChat,
        Self::Excalidraw,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Resources => "All resources",
            Self::Subscriptions => "Subscriptions",
            Self::ResourceGroups => "Resource groups",
            Self::ManagementGroups => "Management groups",
            Self::StorageAccounts => "Storage accounts",
            Self::ContainerRegistries => "Container registries",
            Self::KeyVaults => "Key vaults",
            Self::Entra => "Microsoft Entra",
            Self::EntraUsers => "Users",
            Self::EntraGroups => "Groups",
            Self::EntraAppRegistrations => "App registrations",
            Self::EntraMyUser => "My User",
            Self::AzureDevOpsOrganizations => "DevOps organizations",
            Self::Accounts => "Accounts",
            Self::AzureTenants => "Azure tenants",
            Self::StartingPoints => "Starting points",
            Self::SelectedItems => "Selected items",
            Self::WorkDirs => "Work directories",
            Self::Mods => "Mods",
            Self::FileDrop => "Import files",
            Self::Logs => "Logs",
            Self::BackgroundWork => "Background work",
            Self::About => "About",
            Self::Theme => "Theme",
            Self::ChatTheme => "Chat theme",
            Self::History => "History",
            Self::Tags => "Tags",
            Self::Auditing => "Auditing",
            Self::AzureDevOpsAudit => "Azure DevOps audit",
            Self::StorageAccountAudit => "Storage account audit",
            Self::Pim => "Privileged Identity Management",
            Self::PimEntraRoles => "Microsoft Entra roles",
            Self::PimAzureResources => "Azure resources",
            Self::HelixServers => "Helix servers",
            Self::Notebooks => "Notebooks",
            Self::Excalidraw => "Excalidraw",
            Self::AgentChat => "Chats",
            Self::NotebookExamples => "Examples",
            Self::AgentChatModels => "Models",
            Self::AgentChatTools => "Rules & Profiles",
            Self::AgentChatPrompt => "System prompt",
            Self::DemoMode => "Demo mode",
            Self::ShellCommands => "Commands",
            Self::Registry => "Registry",
        }
    }

    pub(crate) fn is_entra(self) -> bool {
        matches!(
            self,
            Self::Entra
                | Self::EntraUsers
                | Self::EntraGroups
                | Self::EntraAppRegistrations
                | Self::EntraMyUser
        )
    }

    pub(crate) fn is_about_section(self) -> bool {
        matches!(
            self,
            Self::About
                | Self::Theme
                | Self::ChatTheme
                | Self::Logs
                | Self::BackgroundWork
                | Self::Accounts
                | Self::AzureTenants
                | Self::DemoMode
        )
    }

    pub(crate) fn is_audit_section(self) -> bool {
        matches!(
            self,
            Self::Auditing | Self::AzureDevOpsAudit | Self::StorageAccountAudit
        )
    }

    pub(crate) fn is_pim_section(self) -> bool {
        matches!(
            self,
            Self::Pim | Self::PimEntraRoles | Self::PimAzureResources
        )
    }

    /// The main rail opens the Chats inventory. Keeping the inventory's
    /// existing target preserves saved tabs, addresses and navigation history.
    pub(crate) const SHELL_HOME: Self = Self::AgentChat;
    pub(crate) const SHELL_PAGES: [Self; 9] = [
        Self::AgentChat,
        Self::Notebooks,
        Self::NotebookExamples,
        Self::AgentChatModels,
        Self::AgentChatTools,
        Self::AgentChatPrompt,
        Self::ShellCommands,
        Self::Registry,
        Self::Mods,
    ];

    pub(crate) fn main_navigation_title(self) -> &'static str {
        if self == Self::SHELL_HOME {
            "Shell"
        } else {
            self.title()
        }
    }

    pub(crate) fn is_shell_section(self) -> bool {
        Self::SHELL_PAGES.contains(&self)
    }

    pub fn resource_type(self) -> Option<ResourceType> {
        match self {
            Self::Subscriptions => Some(ResourceType::MICROSOFT_DOT_RESOURCES_SLASH_SUBSCRIPTIONS),
            Self::ResourceGroups => {
                Some(ResourceType::MICROSOFT_DOT_RESOURCES_SLASH_SUBSCRIPTIONS_SLASH_RESOURCEGROUPS)
            }
            Self::ManagementGroups => {
                Some(ResourceType::MICROSOFT_DOT_MANAGEMENT_SLASH_MANAGEMENTGROUPS)
            }
            Self::StorageAccounts => {
                Some(ResourceType::MICROSOFT_DOT_STORAGE_SLASH_STORAGEACCOUNTS)
            }
            Self::ContainerRegistries => {
                Some(ResourceType::MICROSOFT_DOT_CONTAINERREGISTRY_SLASH_REGISTRIES)
            }
            Self::KeyVaults => Some(ResourceType::MICROSOFT_DOT_KEYVAULT_SLASH_VAULTS),
            _ => None,
        }
    }
}
