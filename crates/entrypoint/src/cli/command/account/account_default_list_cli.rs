use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// List explicitly configured account defaults across tenant and service namespaces.
#[derive(Debug, Facet)]
pub struct AccountDefaultListArgs {}

impl AccountDefaultListArgs {
    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => store.load_for_account(scope.account_id())?,
            None => store.load()?,
        };
        Ok(CliOutput::facet(catalogue.defaults))
    }
}
