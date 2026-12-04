use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_config::EguiConfig;
use eyre::Result;
use facet::Facet;

/// Clear account isolation for the next GUI launch.
#[derive(Debug, Clone, Facet)]
pub struct EguiDemoModeClearArgs {}

impl EguiDemoModeClearArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        let mut config = EguiConfig::load().await?;
        config.set_demo_account(None);
        cancellation
            .deferred("clearing the GUI demo account", |_| config.save())
            .await
    }
}
