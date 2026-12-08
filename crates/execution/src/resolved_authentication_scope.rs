use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use facet::Facet;
use std::fmt;

/// The concrete authentication identity and service scope pinned for pre-approval
/// review and temporary read-grant matching.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum ResolvedAuthenticationScope {
    Azure(AzureBearerAuthenticationSelection),
    AzureDevOps {
        organization: AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
    },
}

impl fmt::Display for ResolvedAuthenticationScope {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Azure(selection) => selection.fmt(formatter),
            Self::AzureDevOps {
                organization,
                authentication,
            } => write!(formatter, "{organization} · {authentication}"),
        }
    }
}

cloud_terrastodon_registry::register_thing!(ResolvedAuthenticationScope);
