use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::BmcHelixAccountSession;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Show the selected account's recorded sign-in state on a Helix server.
#[derive(Debug, Facet)]
pub struct AccountSessionShowHelixArgs {
    /// Helix account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// BMC Helix server name. Omit to use the configured default server.
    #[facet(figue::named)]
    pub server: Option<BmcHelixServerName>,
}

impl AccountSessionShowHelixArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => {
                scope.validate_argument(&self.account)?;
                store.load_for_account(scope.account_id())?
            }
            None => store.load()?,
        };
        let server = BmcHelixServerStore::configured().get(self.server.as_ref())?;
        let account = catalogue.resolve_bmc_helix(&server.url, Some(&self.account))?;
        let session = catalogue.bmc_helix_session(account.id, &server.url);
        Ok(CliOutput::facet(BmcHelixAccountSession {
            account_id: account.id,
            server: server.url,
            session,
        }))
    }
}
