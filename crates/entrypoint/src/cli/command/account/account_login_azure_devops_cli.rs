use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::io::IsTerminal;
use std::io::Read;

/// Provision an Azure DevOps personal access token from piped standard input.
#[derive(Debug, Facet)]
pub struct AccountLoginAzureDevOpsArgs {
    /// Account UUID or alias among Azure DevOps PAT accounts.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}

impl AccountLoginAzureDevOpsArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        ensure!(
            !std::io::stdin().is_terminal(),
            "pipe the personal access token to standard input so it is not echoed"
        );
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = store.load()?;
        let account = catalogue.resolve_in_namespaces(
            &self.account,
            |namespace| {
                matches!(
                    namespace,
                    CloudTerrastodonAccountNamespace::AzureDevOps { .. }
                )
            },
            " among Azure DevOps PAT accounts",
        )?;
        let mut token = String::new();
        std::io::stdin()
            .read_to_string(&mut token)
            .wrap_err("reading the personal access token from standard input")?;
        let profile = store
            .login(
                account.id,
                Some(CloudTerrastodonCredentialSource::PersonalAccessToken),
                Some(token.trim_end()),
                cancellation,
            )
            .await?;
        Ok(CliOutput::facet(profile))
    }
}
