use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Sign out every registered account and all of its credential sources.
#[derive(Debug, Facet)]
pub struct AccountLogoutAllArgs {}

impl AccountLogoutAllArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let accounts = CloudTerrastodonAccountStore::configured()
            .logout_all_with_executor(executor)
            .await?;
        Ok(CliOutput::facet(accounts))
    }
}
