use crate::CloudTerrastodonAccountAlias;
use crate::CloudTerrastodonAccountId;
use crate::CloudTerrastodonAccountNamespace;
use crate::CloudTerrastodonAccountPrincipal;
use crate::CloudTerrastodonAccountProfile;
use crate::CloudTerrastodonCredentialSource;
use facet::Facet;

/// The identity and preferred sign-in source of an account in the account list.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct CloudTerrastodonAccountListEntry {
    pub id: CloudTerrastodonAccountId,
    pub alias: CloudTerrastodonAccountAlias,
    pub namespace: CloudTerrastodonAccountNamespace,
    pub preferred_source: CloudTerrastodonCredentialSource,
    pub principal: Option<CloudTerrastodonAccountPrincipal>,
}

impl From<CloudTerrastodonAccountProfile> for CloudTerrastodonAccountListEntry {
    fn from(profile: CloudTerrastodonAccountProfile) -> Self {
        Self {
            id: profile.id,
            alias: profile.alias,
            namespace: profile.namespace,
            preferred_source: profile.preferred_source,
            principal: profile.principal,
        }
    }
}

cloud_terrastodon_registry::register_thing!(CloudTerrastodonAccountListEntry);
