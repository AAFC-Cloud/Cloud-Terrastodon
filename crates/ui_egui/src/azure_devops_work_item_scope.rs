use crate::portal_address::format_shell_command;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBacklogId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsTeamId;
use cloud_terrastodon_azure_devops_cli::work_item::backlog::items::AzureDevOpsWorkItemBacklogItemsArgs;
use cloud_terrastodon_azure_devops_cli::work_item::backlog::list::AzureDevOpsWorkItemBacklogListArgs;
use eyre::Result;
use std::hash::Hash;
use std::hash::Hasher;

/// The project-wide recent list or the selected team and its backlog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum AzureDevOpsWorkItemScope {
    #[default]
    Recent,
    Team(AzureDevOpsTeamId),
    Backlog(AzureDevOpsTeamId, AzureDevOpsBacklogId),
}

impl AzureDevOpsWorkItemScope {
    pub fn team(&self) -> Option<AzureDevOpsTeamId> {
        match self {
            Self::Recent => None,
            Self::Team(team) | Self::Backlog(team, _) => Some(*team),
        }
    }

    pub(crate) fn cli_command(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        authentication: AzureDevOpsAuthenticationArgs,
    ) -> Result<Option<String>> {
        match self {
            Self::Recent => Ok(None),
            Self::Team(team) => format_shell_command(
                "ct az devops work-item backlog list".to_owned(),
                &AzureDevOpsWorkItemBacklogListArgs {
                    organization: organization.clone(),
                    project: project.into(),
                    authentication,
                    team: *team,
                    no_cache: false,
                },
            )
            .map(Some),
            Self::Backlog(team, backlog) => format_shell_command(
                "ct az devops work-item backlog items".to_owned(),
                &AzureDevOpsWorkItemBacklogItemsArgs {
                    organization: organization.clone(),
                    project: project.into(),
                    authentication,
                    team: *team,
                    backlog: backlog.clone(),
                    no_cache: false,
                },
            )
            .map(Some),
        }
    }
}

impl Hash for AzureDevOpsWorkItemScope {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Recent => {}
            Self::Team(team) => team.as_ref().hash(state),
            Self::Backlog(team, backlog) => {
                team.as_ref().hash(state);
                backlog.hash(state);
            }
        }
    }
}
