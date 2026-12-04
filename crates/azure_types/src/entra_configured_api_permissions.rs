use crate::EntraApplicationClientId;
use crate::EntraConfiguredApiPermission;
use crate::EntraServicePrincipalObjectId;
use arbitrary::Arbitrary;
use facet::Facet;

/// The configured permissions for one API in an application's
/// [required resource access list](https://learn.microsoft.com/graph/api/resources/requiredresourceaccess?view=graph-rest-1.0).
#[derive(Debug, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
pub struct EntraConfiguredApiPermissions {
    pub resource_app_id: EntraApplicationClientId,
    #[arbitrary(default)]
    pub resource_service_principal_id: Option<EntraServicePrincipalObjectId>,
    #[arbitrary(default)]
    pub api_display_name: Option<String>,
    pub resource_access: Vec<EntraConfiguredApiPermission>,
    /// A service principal lookup failure leaves the declared permissions available.
    #[arbitrary(default)]
    pub lookup_error: Option<String>,
}

cloud_terrastodon_registry::register_thing!(EntraConfiguredApiPermissions);
cloud_terrastodon_registry::register_arbitrary!(EntraConfiguredApiPermissions);
