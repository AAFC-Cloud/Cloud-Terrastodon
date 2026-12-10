use crate::AgentAccountSignIn;
use crate::NotebookAccountSignIn;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::AccountSignInPrompt;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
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
        let (_, authentication) = self.resolve_profile(executor)?;
        AgentAccountSignIn::new(authentication, self.device_code, self.reauthenticate)
    }

    /// Resolve the registered identity for a notebook Accounts-page handoff without signing in.
    pub fn prepare_notebook(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<NotebookAccountSignIn> {
        let (alias, authentication) = self.resolve_profile(executor)?;
        NotebookAccountSignIn::new(alias, authentication, self.device_code, self.reauthenticate)
    }

    fn resolve_profile(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(
        CloudTerrastodonAccountAlias,
        AzureBearerAuthenticationSelection,
    )> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => {
                scope.validate_argument(&self.account)?;
                store.load_for_account(scope.account_id())?
            }
            None => store.load()?,
        };
        self.resolve_in_catalogue(&catalogue, executor)
    }

    fn resolve_in_catalogue(
        &self,
        catalogue: &CloudTerrastodonAccountCatalogue,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(
        CloudTerrastodonAccountAlias,
        AzureBearerAuthenticationSelection,
    )> {
        if let Some(scope) = executor.account_scope() {
            scope.validate_argument(&self.account)?;
        }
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
        Ok((account.alias.clone(), authentication))
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Agent Chat uses the window's interactive sign-in workflow"
        );
        let (_, authentication) = self.resolve_profile(executor)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountSession;
    use cloud_terrastodon_auth_types::CloudTerrastodonCredentialRegistration;
    use cloud_terrastodon_azure::AzureTenantId;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn resolve_in_catalogue_uses_preferred_source_and_validates_device_code() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let tenant_id: AzureTenantId = "11111111-1111-4111-8111-111111111111".parse()?;
            let account_id: CloudTerrastodonAccountId =
                "22222222-2222-4222-8222-222222222222".parse()?;
            let catalogue = CloudTerrastodonAccountCatalogue {
                accounts: vec![CloudTerrastodonAccountProfile {
                    id: account_id,
                    alias: "admin".parse()?,
                    namespace: CloudTerrastodonAccountNamespace::Entra { tenant_id },
                    preferred_source: CloudTerrastodonCredentialSource::AzureCli,
                    principal: None,
                    credentials: vec![CloudTerrastodonCredentialRegistration {
                        credential: CloudTerrastodonAccountCredential::AzureCli { tenant_id },
                        session: CloudTerrastodonAccountSession::Unprovisioned,
                    }],
                }],
                ..Default::default()
            };
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );

            let args = AccountLoginAzureArgs {
                account: "admin".parse()?,
                source: None,
                device_code: false,
                reauthenticate: false,
            };
            let (alias, authentication) = args.resolve_in_catalogue(&catalogue, &executor)?;
            let handoff = NotebookAccountSignIn::new(
                alias,
                authentication,
                args.device_code,
                args.reauthenticate,
            )?;
            assert_eq!(handoff.alias.as_str(), "admin");
            assert_eq!(handoff.authentication().account_id, account_id);
            assert_eq!(
                handoff.authentication().auth_source,
                AzureBearerAuthSource::AzureCli
            );
            assert!(handoff.interactive_sign_in().is_some());
            Ok(())
        })
    }
}
