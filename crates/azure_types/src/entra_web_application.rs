use crate::EntraApplicationRedirectUri;
use crate::EntraApplicationRedirectUriSettings;
use crate::EntraWebApplicationImplicitGrantSettings;
use arbitrary::Arbitrary;
use facet::Facet;

/// [Microsoft Graph v1.0 webApplication](https://learn.microsoft.com/en-us/graph/api/resources/webapplication?view=graph-rest-1.0).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraWebApplication {
    pub home_page_url: Option<String>,
    pub implicit_grant_settings: Option<EntraWebApplicationImplicitGrantSettings>,
    pub logout_url: Option<String>,
    /// SAML redirect settings in the [v1.0 metadata](https://graph.microsoft.com/v1.0/$metadata).
    /// Older cached responses can omit the collection. An empty list means
    /// Graph returned the property without any entries.
    pub redirect_uri_settings: Option<Vec<EntraApplicationRedirectUriSettings>>,
    pub redirect_uris: Vec<EntraApplicationRedirectUri>,
}

cloud_terrastodon_registry::register_thing!(EntraWebApplication);
cloud_terrastodon_registry::register_arbitrary!(EntraWebApplication);
