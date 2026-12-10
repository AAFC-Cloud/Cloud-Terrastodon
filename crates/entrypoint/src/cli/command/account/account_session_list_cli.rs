use super::account_session_list_entry::AccountSessionListEntry;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth_cli::load_visible_account_catalogue;
use cloud_terrastodon_auth_cli::resolve_local_tenant_filter;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List each credential registration's sign-in state and saved Helix server sessions.
#[derive(Debug, Clone, Default, Facet)]
pub struct AccountSessionListArgs {
    /// Restrict the list to Entra accounts in this Azure tenant ID or tracked alias.
    /// Also disambiguates shared --account aliases.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Restrict the list to this account UUID or alias.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl AccountSessionListArgs {
    async fn list_sessions(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<AccountSessionListEntry>> {
        let tenant_id = resolve_local_tenant_filter(self.tenant.as_ref(), executor).await?;
        let catalogue = load_visible_account_catalogue(executor)?;
        self.entries(catalogue, tenant_id, executor.cancellation())
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.list_sessions(executor).await?))
    }

    fn entries(
        self,
        mut catalogue: CloudTerrastodonAccountCatalogue,
        tenant_id: Option<AzureTenantId>,
        cancellation: &CancellationScope,
    ) -> Result<Vec<AccountSessionListEntry>> {
        let namespace =
            tenant_id.map(|tenant_id| CloudTerrastodonAccountNamespace::Entra { tenant_id });
        if let Some(selector) = &self.account {
            let account_id = catalogue.resolve(Some(selector), namespace.as_ref())?.id;
            catalogue.retain_account(account_id);
        } else if let Some(namespace) = namespace {
            catalogue
                .accounts
                .retain(|account| account.namespace == namespace);
            catalogue.bmc_helix_sessions.retain(|record| {
                catalogue
                    .accounts
                    .iter()
                    .any(|account| account.id == record.account_id)
            });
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

impl Operation for AccountSessionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AccountSessionListEntry>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.list_sessions(&executor).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountSessionListArgs);

cloud_terrastodon_registry::register_operation!(
    AccountSessionListArgs,
    cli {
        ask_by_default: true,
    },
);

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
        let azure_tenant = AzureTenantId::new(Uuid::from_u128(5));
        CancellationToken::new().with_scope(|scope| {
            let all = AccountSessionListArgs::default().entries(
                catalogue.clone(),
                None,
                &scope,
            )?;
            assert_eq!(all.len(), 3);
            let azure = all
                .iter()
                .find(|entry| entry.account_id == azure_id)
                .unwrap();
            assert_eq!(azure.source, CloudTerrastodonCredentialSource::AzureCli);
            assert_eq!(azure.server, None);
            assert_eq!(azure.session, CloudTerrastodonAccountSession::Unprovisioned);

            let by_tenant = AccountSessionListArgs {
                tenant: Some(azure_tenant.into()),
                account: None,
            }
            .entries(catalogue.clone(), Some(azure_tenant), &scope)?;
            assert_eq!(by_tenant.len(), 1);
            assert_eq!(by_tenant[0].account_id, azure_id);

            let helix = AccountSessionListArgs {
                tenant: None,
                account: Some("helix".parse()?),
            }
            .entries(catalogue, None, &scope)?;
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
