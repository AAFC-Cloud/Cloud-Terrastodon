use cloud_terrastodon_azure::EntraGroup;
use cloud_terrastodon_azure::EntraGroupId;
use facet::Facet;

/// The group fields exposed by the Entra Groups page in a demo workspace.
#[derive(Debug, Facet)]
pub struct ShellEntraGroupSummary {
    pub id: EntraGroupId,
    pub security_enabled: bool,
    pub visibility: Option<String>,
}

impl From<&EntraGroup> for ShellEntraGroupSummary {
    fn from(group: &EntraGroup) -> Self {
        Self {
            id: group.id,
            security_enabled: group.security_enabled,
            visibility: group.visibility.clone(),
        }
    }
}
