use arbitrary::Arbitrary;
use facet::Facet;

/// An identity used to sign in to an Entra account, as represented by
/// [Microsoft Graph v1.0 `objectIdentity`](https://learn.microsoft.com/en-us/graph/api/resources/objectidentity?view=graph-rest-1.0).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct EntraUserIdentity {
    /// Graph allows custom sign-in types in addition to its well-known values.
    pub sign_in_type: String,
    /// An issuer may be a domain, an identity provider name, or a federation URI.
    pub issuer: String,
    /// The opaque identifier is scoped to its issuer and has no universal format.
    pub issuer_assigned_id: String,
}

cloud_terrastodon_registry::register_thing!(EntraUserIdentity);
cloud_terrastodon_registry::register_arbitrary!(EntraUserIdentity);
