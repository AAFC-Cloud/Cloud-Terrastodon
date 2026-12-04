use super::account_session_list_entry::AccountSessionListEntry;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// List each credential registration's sign-in state and saved Helix server sessions.
#[derive(Debug, Facet)]
pub struct AccountSessionListArgs {
    /// Restrict the list to this account UUID or alias.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl AccountSessionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => store.load_for_account(scope.account_id())?,
            None => store.load()?,
        };
        Ok(CliOutput::facet(
            self.entries(catalogue, executor.cancellation())?,
        ))
    }

    fn entries(
        self,
        mut catalogue: CloudTerrastodonAccountCatalogue,
        cancellation: &CancellationScope,
    ) -> Result<Vec<AccountSessionListEntry>> {
        if let Some(selector) = &self.account {
            let account_id = catalogue.resolve(Some(selector), None)?.id;
            catalogue.retain_account(account_id);
        }
        let mut entries = Vec::new();
        for account in &catalogue.accounts {
            cancellation.bail_if_cancelled()?;
            for slot in &account.credentials {
                let source = slot.credential.source();
                // The profile contains a placeholder registration for Helix.
                // Actual sign-ins are recorded separately against their server.
                if source != CloudTerrastodonCredentialSource::BmcHelix {
                    entries.push(AccountSessionListEntry {
                        account_id: account.id,
                        alias: account.alias.clone(),
                        source,
                        server: None,
                        session: slot.session,
                    });
                }
            }
        }
        for record in &catalogue.bmc_helix_sessions {
            cancellation.bail_if_cancelled()?;
            let account = catalogue.by_id(record.account_id)?;
            entries.push(AccountSessionListEntry {
                account_id: account.id,
                alias: account.alias.clone(),
                source: CloudTerrastodonCredentialSource::BmcHelix,
                server: Some(record.server.clone()),
                session: record.session,
            });
        }
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth::BmcHelixAccountSession;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountSession;
    use cloud_terrastodon_azure::AzureTenantId;
    use cloud_terrastodon_bmc_helix_types::BmcHelixServerUrl;
    use teamy_cancellation::CancellationToken;
    use uuid::Uuid;

    #[test]
    fn list_keeps_helix_server_sessions_and_filters_by_account_alias() -> Result<()> {
        let helix_id = CloudTerrastodonAccountId::new(Uuid::from_u128(1));
        let azure_id = CloudTerrastodonAccountId::new(Uuid::from_u128(2));
        let first_server: BmcHelixServerUrl = "https://first.example.test".parse()?;
        let second_server: BmcHelixServerUrl = "https://second.example.test".parse()?;
        let first_session = CloudTerrastodonAccountSession::Active {
            generation: Uuid::from_u128(3),
        };
        let second_session = CloudTerrastodonAccountSession::Retired {
            generation: Uuid::from_u128(4),
        };
        let catalogue = CloudTerrastodonAccountCatalogue {
            accounts: vec![
                CloudTerrastodonAccountProfile::new(
                    helix_id,
                    "helix".parse()?,
                    CloudTerrastodonAccountCredential::BmcHelix {
                        server: None,
                        username: "user".parse()?,
                    },
                ),
                CloudTerrastodonAccountProfile::new(
                    azure_id,
                    "azure".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: AzureTenantId::new(Uuid::from_u128(5)),
                    },
                ),
            ],
            bmc_helix_sessions: vec![
                BmcHelixAccountSession {
                    account_id: helix_id,
                    server: first_server.clone(),
                    session: first_session,
                },
                BmcHelixAccountSession {
                    account_id: helix_id,
                    server: second_server.clone(),
                    session: second_session,
                },
            ],
            ..Default::default()
        };
        CancellationToken::new().with_scope(|scope| {
            let all =
                AccountSessionListArgs { account: None }.entries(catalogue.clone(), &scope)?;
            assert_eq!(all.len(), 3);
            let azure = all
                .iter()
                .find(|entry| entry.account_id == azure_id)
                .unwrap();
            assert_eq!(azure.source, CloudTerrastodonCredentialSource::AzureCli);
            assert_eq!(azure.server, None);
            assert_eq!(azure.session, CloudTerrastodonAccountSession::Unprovisioned);

            let helix = AccountSessionListArgs {
                account: Some("helix".parse()?),
            }
            .entries(catalogue, &scope)?;
            assert!(helix.iter().all(|entry| entry.account_id == helix_id));
            let sessions = helix
                .iter()
                .map(|entry| (entry.server.as_ref(), entry.session))
                .collect::<Vec<_>>();
            assert_eq!(
                sessions,
                [
                    (Some(&first_server), first_session),
                    (Some(&second_server), second_session),
                ]
            );
            Ok(())
        })
    }
}
