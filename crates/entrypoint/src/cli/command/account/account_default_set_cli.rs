use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Set the default account for its registered tenant or service namespace.
#[derive(Debug, Facet)]
pub struct AccountDefaultSetArgs {
    /// Account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}
impl AccountDefaultSetArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account = catalogue.resolve(Some(&self.account), None)?;
        eyre::ensure!(
            !matches!(
                account.namespace,
                CloudTerrastodonAccountNamespace::BmcHelix { .. }
            ),
            "use `ct account default helix set <account> --server <name>` for a BMC Helix server"
        );
        store.set_default(account.id, cancellation).await?;
        Ok(CliOutput::facet(account.id))
    }
}
