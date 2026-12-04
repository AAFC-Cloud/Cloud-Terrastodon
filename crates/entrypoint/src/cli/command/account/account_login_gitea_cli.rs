use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;

/// Provision a Gitea account from its registered tea configuration.
#[derive(Debug, Facet)]
pub struct AccountLoginGiteaArgs {
    /// Account UUID or alias among Gitea accounts.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}

impl AccountLoginGiteaArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account = catalogue.resolve_in_namespaces(
            &self.account,
            |namespace| matches!(namespace, CloudTerrastodonAccountNamespace::Gitea { .. }),
            " among Gitea accounts",
        )?;
        let profile = store
            .login(
                account.id,
                Some(CloudTerrastodonCredentialSource::Gitea),
                None,
                cancellation,
            )
            .await?;
        Ok(CliOutput::facet(profile))
    }
}
