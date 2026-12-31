use crate::format_shell_command;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_cli::agent::pool::entitlement::list::AzureDevOpsAgentPoolEntitlementListArgs;
use cloud_terrastodon_azure_devops_cli::build::definition::list::AzureDevOpsBuildDefinitionListArgs;
use cloud_terrastodon_azure_devops_cli::group::list::AzureDevOpsGroupListArgs;
use cloud_terrastodon_azure_devops_cli::project::show::AzureDevOpsProjectShowArgs;
use cloud_terrastodon_azure_devops_cli::repo::list::AzureDevOpsRepoListArgs;
use cloud_terrastodon_azure_devops_cli::service_endpoint::list::AzureDevOpsServiceEndpointListArgs;
use cloud_terrastodon_azure_devops_cli::team::list::AzureDevOpsTeamListArgs;
use cloud_terrastodon_azure_devops_cli::test::plan::list::AzureDevOpsTestPlanListArgs;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectId;
use eyre::Result;
use facet::Facet;

/// Project pages reproducible with a fixed project ID and no transient filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[repr(u8)]
pub enum ProjectInspection {
    Overview,
    Repositories,
    Groups,
    Teams,
    ServiceConnections,
    AgentPools,
    Pipelines,
    TestPlans,
}

impl ProjectInspection {
    pub(crate) fn command(
        self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        authentication: AzureDevOpsAuthSelection,
    ) -> Result<String> {
        let organization = organization.clone();
        let authentication = authentication.into();
        let project = project.into();
        match self {
            Self::Overview => format_shell_command(
                "ct az devops project show".to_owned(),
                &AzureDevOpsProjectShowArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::Repositories => format_shell_command(
                "ct az devops repo list".to_owned(),
                &AzureDevOpsRepoListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::Groups => format_shell_command(
                "ct az devops project group list".to_owned(),
                &AzureDevOpsGroupListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::Teams => format_shell_command(
                "ct az devops project team list".to_owned(),
                &AzureDevOpsTeamListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::ServiceConnections => format_shell_command(
                "ct az devops service-endpoint list".to_owned(),
                &AzureDevOpsServiceEndpointListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::AgentPools => format_shell_command(
                "ct az devops agent pool entitlement list".to_owned(),
                &AzureDevOpsAgentPoolEntitlementListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                    pool: None,
                },
            ),
            Self::Pipelines => format_shell_command(
                "ct az devops build definition list".to_owned(),
                &AzureDevOpsBuildDefinitionListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                    name: None,
                    path: None,
                    include_latest_builds: true,
                },
            ),
            Self::TestPlans => format_shell_command(
                "ct az devops test plan list".to_owned(),
                &AzureDevOpsTestPlanListArgs {
                    organization,
                    project,
                    authentication,
                    no_cache: false,
                },
            ),
        }
    }
}
