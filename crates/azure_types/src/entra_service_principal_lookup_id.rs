use crate::EntraApplicationClientId;
use crate::EntraServicePrincipalObjectId;
use arbitrary::Arbitrary;
use facet::Facet;

/// A [Graph service principal key](https://learn.microsoft.com/graph/api/serviceprincipal-get?view=graph-rest-1.0#http-request).
#[derive(Arbitrary, Clone, Copy, Debug, Facet)]
#[repr(u8)]
pub enum EntraServicePrincipalLookupId {
    ObjectId(EntraServicePrincipalObjectId),
    ApplicationClientId(EntraApplicationClientId),
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalLookupId);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalLookupId);
