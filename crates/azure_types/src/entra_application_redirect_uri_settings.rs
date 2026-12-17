use crate::EntraApplicationRedirectUri;
use arbitrary::Arbitrary;
use facet::Facet;

/// One SAML redirect entry from `webApplication.redirectUriSettings` in the
/// [Graph v1.0 metadata](https://graph.microsoft.com/v1.0/$metadata).
/// The [Graph beta reference](https://learn.microsoft.com/graph/api/resources/redirecturisettings?view=graph-rest-beta)
/// describes how the index identifies a redirect URI during SAML sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraApplicationRedirectUriSettings {
    pub index: Option<i32>,
    pub uri: Option<EntraApplicationRedirectUri>,
    #[facet(rename = "@odata.type")]
    pub odata_type: Option<String>,
}

cloud_terrastodon_registry::register_thing!(EntraApplicationRedirectUriSettings);
cloud_terrastodon_registry::register_arbitrary!(EntraApplicationRedirectUriSettings);
