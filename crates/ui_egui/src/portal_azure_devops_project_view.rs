use crate::icons::DEVOPS_PROJECT_ICON;
use crate::icons::navigation_icon;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_azure::PercentEncodeExt;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_iconography::NavigationIcon;
use eframe::egui::ImageSource;
use facet::Facet;

/// A section of an Azure DevOps project's resource page.
#[derive(Clone, Copy, Debug, Eq, Facet, Hash, PartialEq)]
#[repr(u8)]
pub enum PortalAzureDevOpsProjectView {
    Overview,
    Repositories,
    WorkItems,
    Groups,
    Teams,
    ServiceConnections,
    AgentPools,
    Pipelines,
    TestPlans,
}

impl PortalAzureDevOpsProjectView {
    pub(crate) const ALL: [Self; 9] = [
        Self::Overview,
        Self::Repositories,
        Self::WorkItems,
        Self::Groups,
        Self::Teams,
        Self::ServiceConnections,
        Self::AgentPools,
        Self::Pipelines,
        Self::TestPlans,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Repositories => "Repos",
            Self::WorkItems => "Work items",
            Self::Groups => "Groups",
            Self::Teams => "Teams",
            Self::ServiceConnections => "Service connections",
            Self::AgentPools => "Agent pools",
            Self::Pipelines => "Pipelines",
            Self::TestPlans => "Test plans",
        }
    }

    pub(crate) fn icon(self) -> ImageSource<'static> {
        match self {
            Self::Overview => DEVOPS_PROJECT_ICON,
            Self::Repositories => navigation_icon(NavigationIcon::DEVOPS_REPOS),
            Self::WorkItems => navigation_icon(NavigationIcon::DEVOPS_WORK_ITEMS),
            Self::Groups => navigation_icon(NavigationIcon::ACCESS_CONTROL),
            Self::Teams => navigation_icon(NavigationIcon::ENTRA_GROUP),
            Self::ServiceConnections => navigation_icon(NavigationIcon::DEVOPS_SERVICE_CONNECTIONS),
            Self::AgentPools => navigation_icon(NavigationIcon::DEVOPS_AGENT_POOLS),
            Self::Pipelines => navigation_icon(NavigationIcon::DEVOPS_PIPELINES),
            Self::TestPlans => navigation_icon(NavigationIcon::DEVOPS_TEST_PLANS),
        }
    }

    pub(crate) fn target(
        self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
    ) -> PortalTabTarget {
        PortalTabTarget::AzureDevOpsProject {
            organization: Box::new(organization.clone()),
            project,
            view: self,
        }
    }

    /// Browse the [project in Azure DevOps](https://learn.microsoft.com/en-us/azure/devops/project/navigation/).
    pub(crate) fn portal_url(
        self,
        organization: &AzureDevOpsOrganizationUrl,
        project_name: &str,
    ) -> String {
        let section = match self {
            Self::Overview => "",
            Self::Repositories => "/_git",
            Self::WorkItems => "/_workitems",
            Self::Groups => "/_settings/security",
            Self::Teams => "/_settings/teams",
            Self::ServiceConnections => "/_settings/adminservices",
            Self::AgentPools => "/_settings/agentqueues",
            Self::Pipelines => "/_build",
            Self::TestPlans => "/_testPlans",
        };
        format!(
            "{}/{}{section}",
            organization.expanded_form().trim_end_matches('/'),
            project_name.percent_encode()
        )
    }
}
