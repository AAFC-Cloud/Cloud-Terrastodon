use crate::EntraApplicationClientId;
use crate::EntraResourceAccess;
use arbitrary::Arbitrary;
use facet::Facet;

/// Configured permissions for one API from an application's
/// [Microsoft Graph v1.0 manifest](https://learn.microsoft.com/en-us/graph/api/resources/requiredresourceaccess?view=graph-rest-1.0).
#[derive(Arbitrary, Clone, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraRequiredResourceAccess {
    pub resource_app_id: EntraApplicationClientId,
    pub resource_access: Vec<EntraResourceAccess>,
}

cloud_terrastodon_registry::register_thing!(EntraRequiredResourceAccess);
cloud_terrastodon_registry::register_arbitrary!(EntraRequiredResourceAccess);
