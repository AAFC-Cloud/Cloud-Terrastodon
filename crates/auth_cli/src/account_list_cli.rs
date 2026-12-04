use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountListEntry;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List registered account identities and their preferred sign-in sources.
#[derive(Debug, Facet)]
pub struct AccountListArgs {}

impl AccountListArgs {
    pub fn static_source_shape(&self) -> &'static Shape {
        <Vec<CloudTerrastodonAccountListEntry>>::SHAPE
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => store.load_for_account(scope.account_id())?,
            None => store.load()?,
        };
        Ok(CliOutput::facet(
            catalogue
                .accounts
                .into_iter()
                .map(CloudTerrastodonAccountListEntry::from)
                .collect::<Vec<_>>(),
        ))
    }
}

cloud_terrastodon_registry::register_agent_command!(AccountListArgs, ask_by_default: true, effects = [Read]);
