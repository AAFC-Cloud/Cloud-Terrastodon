use crate::bmc_helix_password_prompt::BmcHelixPasswordPrompt;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountSession;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Sign in to BMC Helix with an interactive password prompt.
#[derive(Debug, Facet)]
pub struct AccountLoginHelixArgs {
    /// Account UUID or alias among BMC Helix accounts.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// BMC Helix server name. Omit to use the configured default server.
    #[facet(figue::named)]
    pub server: Option<BmcHelixServerName>,
    /// Replace the saved session on this server.
    #[facet(figue::named, default)]
    pub reauthenticate: bool,
}

impl AccountLoginHelixArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let server = BmcHelixServerStore::configured().get(self.server.as_ref())?;
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account_id = catalogue
            .resolve_bmc_helix(&server.url, Some(&self.account))?
            .id;
        let active = matches!(
            catalogue.bmc_helix_session(account_id, &server.url),
            CloudTerrastodonAccountSession::Active { .. }
        );
        ensure!(
            self.reauthenticate || !active,
            "selected account already has an active BMC Helix session on {}; sign out before signing in again",
            server.name
        );
        let password = BmcHelixPasswordPrompt::read(&server, executor.cancellation()).await?;
        if active {
            store
                .logout_bmc_helix_with_executor(account_id, &server.url, executor)
                .await?;
        }
        let session = store
            .sign_in_to_bmc_helix(account_id, &server.url, &password, executor.cancellation())
            .await?;
        Ok(CliOutput::facet(session))
    }
}
