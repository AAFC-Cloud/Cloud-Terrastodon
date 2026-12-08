use crate::AzureBearerAuthenticationSelection;
use crate::CloudTerrastodonAccountId;
use arbitrary::Arbitrary;
use facet::Facet;
use std::fmt;

/// Credential selection carried by a serializable Azure DevOps request.
///
/// Bearer acquisition requires an explicit tenant, including Azure CLI. PAT
/// selection is tenant-independent; the execution provider supplies the secret.
/// Organization and project scope remain properties of the service request.
/// See [Azure DevOps authentication methods](https://learn.microsoft.com/en-us/azure/devops/integrate/get-started/authentication/authentication-guidance?view=azure-devops).
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Arbitrary, Facet)]
#[repr(u8)]
pub enum AzureDevOpsAuthSelection {
    Bearer(AzureBearerAuthenticationSelection),
    PersonalAccessToken {
        account_id: CloudTerrastodonAccountId,
    },
}

impl fmt::Display for AzureDevOpsAuthSelection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bearer(selection) => selection.fmt(formatter),
            Self::PersonalAccessToken { account_id } => {
                write!(formatter, "--account {account_id} --auth-source pat")
            }
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsAuthSelection);
cloud_terrastodon_registry::register_invocation_constraint!(
    AzureDevOpsAuthSelection,
    "Azure DevOps authentication identity"
);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsAuthSelection);
