use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_config::EguiConfig;
use eyre::Result;
use facet::Facet;

/// Restrict the next GUI launch to the selected account and its tenant.
#[derive(Debug, Clone, Facet)]
pub struct EguiDemoModeSetArgs {
    /// Registered account UUID or unambiguous alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}

impl EguiDemoModeSetArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        let account = CloudTerrastodonAccountStore::configured()
            .load()?
            .resolve(Some(&self.account), None)?
            .id;
        let mut config = EguiConfig::load().await?;
        config.set_demo_account(Some(account));
        cancellation
            .deferred("saving the GUI demo account", |_| config.save())
            .await
    }
}
