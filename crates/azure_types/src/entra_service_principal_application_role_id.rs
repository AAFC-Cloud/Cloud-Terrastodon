use arbitrary::Arbitrary;
use facet::Facet;

/// The [app role ID](https://learn.microsoft.com/graph/api/resources/approle?view=graph-rest-1.0#properties)
/// defined by a resource service principal.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Arbitrary, Facet)]
#[facet(json::proxy = String)]
pub struct EntraServicePrincipalApplicationRoleId(uuid::Uuid);

crate::impl_uuid_newtype!(EntraServicePrincipalApplicationRoleId);

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalApplicationRoleId);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalApplicationRoleId);
