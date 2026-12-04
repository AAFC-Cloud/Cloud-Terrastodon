use crate::AzureBearerAuthenticationSelection;
use crate::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use facet::Facet;
use std::fmt;

/// The service scope and resolved credential selection of a prepared Azure shell command.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[repr(u8)]
pub enum AzureShellIdentity {
    Azure(AzureBearerAuthenticationSelection),
    AzureDevOps {
        organization: AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
    },
}

impl fmt::Display for AzureShellIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let selection = match self {
            Self::Azure(selection) => selection,
            Self::AzureDevOps {
                organization,
                authentication,
            } => {
                write!(formatter, "--org {organization} ")?;
                match authentication {
                    AzureDevOpsAuthSelection::Bearer(selection) => selection,
                    AzureDevOpsAuthSelection::PersonalAccessToken { account_id } => {
                        return write!(formatter, "--account {account_id} --auth-source pat");
                    }
                }
            }
        };
        write!(
            formatter,
            "--tenant {} --account {} --auth-source {}",
            selection.tenant_id, selection.account_id, selection.auth_source
        )
    }
}
