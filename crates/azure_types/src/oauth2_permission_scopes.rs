use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

#[derive(Debug, Hash, Eq, PartialEq, Arbitrary, Facet)]
#[repr(C)]
pub enum OAuth2PermissionScopeKind {
    Admin,
    User,
}
#[derive(Debug, Hash, Eq, PartialEq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OAuth2PermissionScope {
    #[facet(rename = "adminConsentDescription")]
    pub admin_consent_description: Option<String>,
    #[facet(rename = "adminConsentDisplayName")]
    pub admin_consent_display_name: Option<String>,
    #[facet(rename = "id")]
    pub id: Uuid,
    #[facet(rename = "isEnabled")]
    pub is_enabled: bool,
    #[facet(rename = "type")]
    pub kind: Option<OAuth2PermissionScopeKind>,
    /// Nullable scope origin in the [Graph v1.0 metadata](https://github.com/microsoftgraph/msgraph-metadata/blob/master/schemas/v1.0-USNat.csdl).
    pub origin: Option<String>,
    #[facet(rename = "userConsentDescription")]
    pub user_consent_description: Option<String>,
    #[facet(rename = "userConsentDisplayName")]
    pub user_consent_display_name: Option<String>,
    #[facet(rename = "value")]
    pub value: Option<String>,
}

cloud_terrastodon_registry::register_thing!(OAuth2PermissionScopeKind);
cloud_terrastodon_registry::register_arbitrary!(OAuth2PermissionScopeKind);
cloud_terrastodon_registry::register_thing!(OAuth2PermissionScope);
cloud_terrastodon_registry::register_arbitrary!(OAuth2PermissionScope);
