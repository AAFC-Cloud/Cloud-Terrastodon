use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Sign out of a single BMC Helix server.
#[derive(Debug, Facet)]
pub struct AccountLogoutHelixArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// Tracked Helix server name. Omit to use the default server.
    #[facet(figue::named)]
    pub server: Option<BmcHelixServerName>,
}

impl AccountLogoutHelixArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let server = BmcHelixServerStore::configured().get(self.server.as_ref())?;
        let store = CloudTerrastodonAccountStore::configured();
        let account_id = store
            .resolve_bmc_helix(&server.url, Some(&self.account))?
            .id;
        store
            .logout_bmc_helix_with_executor(account_id, &server.url, executor)
            .await?;
        Ok(CliOutput::facet(account_id))
    }
}
