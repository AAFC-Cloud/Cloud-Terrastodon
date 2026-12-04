use crate::EntraApplicationRedirectUri;
use arbitrary::Arbitrary;
use facet::Facet;

/// [Microsoft Graph v1.0 publicClientApplication](https://learn.microsoft.com/en-us/graph/api/resources/publicclientapplication?view=graph-rest-1.0).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraPublicClientApplication {
    pub redirect_uris: Vec<EntraApplicationRedirectUri>,
}

cloud_terrastodon_registry::register_thing!(EntraPublicClientApplication);
cloud_terrastodon_registry::register_arbitrary!(EntraPublicClientApplication);
