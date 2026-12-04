use crate::EntraApplicationClientId;
use crate::EntraServicePrincipalApplicationRole;
use crate::EntraServicePrincipalObjectId;
use crate::OAuth2PermissionScope;
use arbitrary::Arbitrary;
use facet::Facet;
use url::Url;

/// The roles and delegated scopes exposed by a [Graph service principal](https://learn.microsoft.com/graph/api/resources/serviceprincipal?view=graph-rest-1.0#properties).
#[derive(Debug, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraServicePrincipalApiPermissionCatalogue {
    #[facet(rename = "@odata.context")]
    #[arbitrary(default)]
    pub context: Option<Url>,
    pub id: EntraServicePrincipalObjectId,
    pub app_id: EntraApplicationClientId,
    pub app_display_name: Option<String>,
    pub display_name: String,
    pub app_roles: Vec<EntraServicePrincipalApplicationRole>,
    pub oauth2_permission_scopes: Vec<OAuth2PermissionScope>,
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalApiPermissionCatalogue);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalApiPermissionCatalogue);
