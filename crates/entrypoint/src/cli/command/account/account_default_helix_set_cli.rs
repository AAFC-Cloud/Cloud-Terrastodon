use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Set a tracked BMC Helix server's default account.
#[derive(Debug, Facet)]
pub struct AccountDefaultHelixSetArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// Tracked Helix server name.
    #[facet(figue::named)]
    pub server: BmcHelixServerName,
}

impl AccountDefaultHelixSetArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        let server = BmcHelixServerStore::configured().get(Some(&self.server))?;
        let store = CloudTerrastodonAccountStore::configured();
        let account_id = store
            .resolve_bmc_helix(&server.url, Some(&self.account))?
            .id;
        store
            .set_bmc_helix_default(&server.url, account_id, cancellation)
            .await?;
        Ok(CliOutput::facet(account_id))
    }
}
