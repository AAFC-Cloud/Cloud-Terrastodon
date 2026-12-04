use crate::EntraServicePrincipalObjectId;
use arbitrary::Arbitrary;
use facet::Facet;
use url::Url;

/// The object ID projection of a [Microsoft Graph v1.0 service principal](https://learn.microsoft.com/graph/api/serviceprincipal-get?view=graph-rest-1.0).
#[derive(Debug, Clone, Facet, Arbitrary)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraServicePrincipalIdResponse {
    #[facet(rename = "@odata.context")]
    #[arbitrary(default)]
    pub context: Option<Url>,
    pub id: EntraServicePrincipalObjectId,
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalIdResponse);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalIdResponse);
