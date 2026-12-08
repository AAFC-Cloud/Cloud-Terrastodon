use crate::AgentAccountSignIn;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::AccountSignInPrompt;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Sign in to a registered Microsoft Entra account.
#[derive(Debug, Facet)]
pub struct AccountLoginAzureArgs {
    /// Account UUID or alias among Entra accounts.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// Select azure-cli, browser, or workload-identity. Omit to use the account preference.
    #[facet(figue::named)]
    pub source: Option<AzureBearerAuthSource>,
    /// Use device-code sign-in for an Azure CLI registration.
    #[facet(figue::named, default)]
    pub device_code: bool,
    /// Retire the current session for the selected credential before signing in again.
    #[facet(figue::named, default)]
    pub reauthenticate: bool,
}

impl AccountLoginAzureArgs {
    /// Resolve the registered identity for a GUI sign-in without acquiring credentials.
    pub fn prepare_agent(&self, executor: &CloudTerrastodonExecutor) -> Result<AgentAccountSignIn> {
        ensure!(
            matches!(
                self.source,
                Some(AzureBearerAuthSource::AzureCli | AzureBearerAuthSource::Browser)
            ),
            "Agent Chat sign-in requires --source azure-cli or --source browser"
        );
        AgentAccountSignIn::new(
            self.resolve(executor)?,
            self.device_code,
            self.reauthenticate,
        )
    }

    fn resolve(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<AzureBearerAuthenticationSelection> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => {
                scope.validate_argument(&self.account)?;
                store.load_for_account(scope.account_id())?
            }
            None => store.load()?,
        };
        let account = catalogue.resolve_in_namespaces(
            &self.account,
            |namespace| matches!(namespace, CloudTerrastodonAccountNamespace::Entra { .. }),
            " among Entra accounts",
        )?;
        let authentication = account
            .azure_bearer_selection(self.source.map_or(AuthSource::Auto, AuthSource::from))?;
        if let Some(scope) = executor.account_scope() {
            scope.validate_selection(authentication.into())?;
        }
        ensure!(
            !self.device_code || authentication.auth_source == AzureBearerAuthSource::AzureCli,
            "--device-code requires the Azure CLI credential source"
        );
        Ok(authentication)
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Agent Chat uses the window's interactive sign-in workflow"
        );
        let authentication = self.resolve(executor)?;
        let account_id = authentication.account_id;
        let source = CloudTerrastodonCredentialSource::try_from(AuthSource::from(
            authentication.auth_source,
        ))?;
        let store = CloudTerrastodonAccountStore::configured();
        if self.reauthenticate {
            store
                .retire_for_reauthentication(account_id, source, executor)
                .await?;
        }
        let profile = if self.device_code {
            store
                .sign_in_with_azure_cli_device_code(
                    account_id,
                    &AccountSignInPrompt::print,
                    executor.cancellation(),
                )
                .await?
        } else {
            store
                .login(account_id, Some(source), None, executor.cancellation())
                .await?
        };
        Ok(CliOutput::facet(profile))
    }
}

cloud_terrastodon_registry::register_thing!(AccountLoginAzureArgs);
cloud_terrastodon_registry::register_agent_command!(AccountLoginAzureArgs, ask_by_default: true, effects = [Write, Solicit]);
