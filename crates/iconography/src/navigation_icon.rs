/// Embedded portal artwork shared by navigation and drawing clients.
#[derive(Clone, Copy)]
pub struct NavigationIcon {
    pub key: &'static str,
    pub name: &'static str,
    pub area: &'static str,
    pub uri: &'static str,
    pub bytes: &'static [u8],
}

macro_rules! navigation_icons {
    ($($id:ident, $key:literal, $name:literal, $area:literal, $file:literal;)*) => {
        impl NavigationIcon {
            $(pub const $id: Self = Self {
                key: concat!("Navigation", $key, "Icon"),
                name: $name,
                area: $area,
                uri: concat!("bytes://navigation/", $file),
                bytes: include_bytes!(concat!("../navigation/", $file)),
            };)*
            pub const ALL: &'static [Self] = &[$(Self::$id,)*];
        }
    };
}

navigation_icons! {
    SUBSCRIPTIONS_PNG, "SubscriptionsPng", "Subscriptions (PNG)", "resources", "10002-icon-service-Subscriptions-4x.png";
    RESOURCE_GROUPS_PNG, "ResourceGroupsPng", "Resource groups (PNG)", "resources", "10007-icon-service-Resource-Groups-4x.png";
    ABOUT, "About", "About", "portal", "about.svg";
    ACCESS_CONTROL, "AccessControl", "Access control", "identity", "access-control.svg";
    ACTIVITY_LOG, "ActivityLog", "Activity log", "portal", "activity-log.svg";
    ADD_MOD, "AddMod", "Add mod", "portal", "add-mod.svg";
    AGENT_CHAT, "AgentChat", "Agent chat", "chat", "agent-chat.svg";
    AUDITING, "Auditing", "Auditing", "portal", "auditing.svg";
    BACK, "Back", "Back", "portal", "back.svg";
    BMC_HELIX, "BmcHelix", "BMC Helix", "portal", "bmc-helix.svg";
    DEVOPS_PNG, "DevOpsPng", "Azure DevOps (PNG)", "devops", "10261-icon-service-Azure-DevOps-4x.png";
    DEVOPS_AGENT_POOLS, "DevOpsAgentPools", "Azure DevOps agent pools", "devops", "devops-agent-pools.svg";
    DEVOPS_PIPELINES, "DevOpsPipelines", "Azure DevOps pipelines", "devops", "devops-pipelines.svg";
    DEVOPS_PROJECTS, "DevOpsProjects", "Azure DevOps projects", "devops", "devops-projects.svg";
    DEVOPS_REPOS, "DevOpsRepos", "Azure DevOps repos", "devops", "devops-repos.svg";
    DEVOPS_SERVICE_CONNECTIONS, "DevOpsServiceConnections", "Azure DevOps service connections", "devops", "devops-service-connections.svg";
    DEVOPS_TEST_PLANS, "DevOpsTestPlans", "Azure DevOps test plans", "devops", "devops-test-plans.svg";
    DEVOPS_WORK_ITEMS, "DevOpsWorkItems", "Azure DevOps work items", "devops", "devops-work-items.svg";
    ENTRA_API_PERMISSIONS, "EntraApiPermissions", "Entra API permissions", "identity", "entra-api-permissions.svg";
    ENTRA_APP_REGISTRATIONS, "EntraAppRegistrations", "Entra app registrations", "identity", "entra-app-registrations.svg";
    ENTRA_DIRECTORY, "EntraDirectory", "Entra directory", "identity", "entra-directory.svg";
    ENTRA_GROUP, "EntraGroup", "Entra group", "identity", "entra-group.svg";
    ENTRA_USER, "EntraUser", "Entra user", "identity", "entra-user.svg";
    EXCALIDRAW, "Excalidraw", "Excalidraw", "portal", "excalidraw.svg";
    HISTORY, "History", "History", "portal", "history.svg";
    HOME, "Home", "Home", "portal", "home.svg";
    IAM_SERVICE_PRINCIPAL, "IamServicePrincipal", "IAM service principal", "identity", "iam-service-principal.svg";
    IAM_USER, "IamUser", "IAM user", "identity", "iam-user.svg";
    IMPORT_FILES, "ImportFiles", "Import files", "portal", "import-files.svg";
    LIMITS, "Limits", "Limits", "portal", "limits.svg";
    LOGS, "Logs", "Logs", "portal", "logs.svg";
    MODEL, "Model", "Model", "chat", "model.svg";
    MODS, "Mods", "Mods", "portal", "mods.svg";
    NOTEBOOK, "Notebook", "Notebook", "portal", "notebook.svg";
    PIM, "Pim", "PIM", "identity", "pim.svg";
    REGISTRY, "Registry", "Registry", "portal", "registry.svg";
    RULES, "Rules", "Rules", "chat", "rules.svg";
    SELECTED_ITEMS, "SelectedItems", "Selected items", "portal", "selected-items.svg";
    SETTINGS, "Settings", "Settings", "portal", "settings.svg";
    SHELL, "Shell", "Shell", "portal", "shell.svg";
    STARTING_POINTS, "StartingPoints", "Starting points", "portal", "starting-points.svg";
    TAG, "Tag", "Tag", "portal", "tag.svg";
    TAGS, "Tags", "Tags", "portal", "tags.svg";
    WORK_DIRECTORIES, "WorkDirectories", "Work directories", "portal", "work-directories.svg";
}
