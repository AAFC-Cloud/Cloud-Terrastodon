use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Sign out a registered account across its services and servers.
#[derive(Debug, Facet)]
pub struct AccountLogoutProfileArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// Retire this credential source only. Omit to retire every source on the account.
    #[facet(figue::named)]
    pub source: Option<CloudTerrastodonCredentialSource>,
}

impl AccountLogoutProfileArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let account_id = store.load()?.resolve(Some(&self.account), None)?.id;
        store
            .logout_with_executor(account_id, self.source, executor)
            .await?;
        Ok(CliOutput::facet(account_id))
    }
}
