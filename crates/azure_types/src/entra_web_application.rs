use crate::EntraApplicationRedirectUri;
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
    pub redirect_uris: Vec<EntraApplicationRedirectUri>,
}

cloud_terrastodon_registry::register_thing!(EntraWebApplication);
cloud_terrastodon_registry::register_arbitrary!(EntraWebApplication);
