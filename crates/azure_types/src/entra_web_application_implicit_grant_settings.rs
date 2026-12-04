use arbitrary::Arbitrary;
use facet::Facet;

/// [Microsoft Graph v1.0 implicitGrantSettings](https://learn.microsoft.com/en-us/graph/api/resources/implicitgrantsettings?view=graph-rest-1.0).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraWebApplicationImplicitGrantSettings {
    pub enable_access_token_issuance: Option<bool>,
    pub enable_id_token_issuance: Option<bool>,
}

cloud_terrastodon_registry::register_thing!(EntraWebApplicationImplicitGrantSettings);
cloud_terrastodon_registry::register_arbitrary!(EntraWebApplicationImplicitGrantSettings);
