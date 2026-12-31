use crate::format_shell_command;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserApplicationAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserAzureRoleAssignmentsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserOwnedApplicationsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserOwnedGroupsArgs;
use cloud_terrastodon_azure_cli::entra::user::AzureEntraUserShowArgs;
use eyre::Result;
use facet::Facet;

/// Read-only views which uniquely identify the directory user by object ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[repr(u8)]
pub enum EntraUserInspection {
    Overview,
    DirectoryAttributes,
    GroupOwnerships,
    ApplicationOwnership,
    ApplicationAssignments,
    AzureRoleAssignments,
}

impl EntraUserInspection {
    pub(crate) fn command(
        self,
        user_id: EntraUserId,
        authentication: AzureBearerAuthenticationSelection,
    ) -> Result<String> {
        let authentication = authentication.into();
        match self {
            Self::Overview | Self::DirectoryAttributes => format_shell_command(
                "ct az entra user show".to_owned(),
                &AzureEntraUserShowArgs {
                    user: user_id.into(),
                    authentication,
                    no_cache: false,
                    deep: self == Self::DirectoryAttributes,
                },
            ),
            Self::GroupOwnerships => format_shell_command(
                "ct az entra user owned-groups".to_owned(),
                &AzureEntraUserOwnedGroupsArgs {
                    user_id,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::ApplicationOwnership => format_shell_command(
                "ct az entra user owned-applications".to_owned(),
                &AzureEntraUserOwnedApplicationsArgs {
                    user_id,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::ApplicationAssignments => format_shell_command(
                "ct az entra user application-assignments".to_owned(),
                &AzureEntraUserApplicationAssignmentsArgs {
                    user_id,
                    authentication,
                    no_cache: false,
                },
            ),
            Self::AzureRoleAssignments => format_shell_command(
                "ct az entra user azure-role-assignments".to_owned(),
                &AzureEntraUserAzureRoleAssignmentsArgs {
                    user_id,
                    authentication,
                    no_cache: false,
                },
            ),
        }
    }
}
