use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountSession;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerUrl;
use facet::Facet;

/// Local sign-in state for a credential registration or a specific Helix server.
#[derive(Debug, Facet)]
pub struct AccountSessionListEntry {
    pub account_id: CloudTerrastodonAccountId,
    pub alias: CloudTerrastodonAccountAlias,
    pub source: CloudTerrastodonCredentialSource,
    /// The server associated with a saved Helix session.
    pub server: Option<BmcHelixServerUrl>,
    pub session: CloudTerrastodonAccountSession,
}
