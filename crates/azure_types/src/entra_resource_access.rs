use crate::EntraResourceAccessKind;
use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

/// A configured delegated scope or application role from the target API's
/// [Microsoft Graph v1.0 resource access declaration](https://learn.microsoft.com/en-us/graph/api/resources/resourceaccess?view=graph-rest-1.0).
#[derive(Arbitrary, Clone, Debug, Eq, Facet, PartialEq)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraResourceAccess {
    pub id: Uuid,
    #[facet(rename = "type")]
    pub kind: EntraResourceAccessKind,
}

cloud_terrastodon_registry::register_thing!(EntraResourceAccess);
cloud_terrastodon_registry::register_arbitrary!(EntraResourceAccess);
