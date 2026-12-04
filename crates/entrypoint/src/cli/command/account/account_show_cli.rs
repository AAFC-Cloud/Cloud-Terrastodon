use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Show the account profile and its registered sign-in mechanisms.
#[derive(Debug, Facet)]
pub struct AccountShowArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}

impl AccountShowArgs {
    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account = catalogue.resolve(Some(&self.account), None)?;
        Ok(CliOutput::facet(account.clone()))
    }
}
