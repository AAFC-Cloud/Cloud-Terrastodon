use cloud_terrastodon_azure::OAuth2PermissionGrantId;
use facet::Facet;

/// Result of updating or removing an Entra OAuth2 permission grant.
#[derive(Debug, Clone, Facet)]
pub struct AzureEntraOAuth2PermissionGrantUpdateOutput {
    pub deleted: bool,
    pub id: OAuth2PermissionGrantId,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub scope: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureEntraOAuth2PermissionGrantUpdateOutput);
