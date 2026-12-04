use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Clear a tracked BMC Helix server's default account.
#[derive(Debug, Facet)]
pub struct AccountDefaultHelixClearArgs {
    /// Tracked Helix server name.
    #[facet(figue::named)]
    pub server: BmcHelixServerName,
}

impl AccountDefaultHelixClearArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        let server = BmcHelixServerStore::configured().get(Some(&self.server))?;
        CloudTerrastodonAccountStore::configured()
            .clear_bmc_helix_default(&server.url, cancellation)
            .await?;
        Ok(CliOutput::facet(server))
    }
}
