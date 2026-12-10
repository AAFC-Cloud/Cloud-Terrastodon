use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth::CloudTerrastodonAccountDefault;
use cloud_terrastodon_auth_cli::load_visible_account_catalogue;
use cloud_terrastodon_auth_cli::profile_matches_account_filter;
use cloud_terrastodon_auth_cli::resolve_local_tenant_filter;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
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
use std::collections::HashSet;

/// List explicitly configured account defaults across tenant and service namespaces.
#[derive(Debug, Clone, Default, Facet)]
pub struct AccountDefaultListArgs {
    /// Filter defaults to this Azure tenant ID or tracked alias.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Filter defaults pointing to this account UUID or alias.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl AccountDefaultListArgs {
    fn filter_defaults(
        &self,
        catalogue: CloudTerrastodonAccountCatalogue,
        tenant_id: Option<AzureTenantId>,
    ) -> Vec<CloudTerrastodonAccountDefault> {
        let matching_accounts: Option<HashSet<CloudTerrastodonAccountId>> =
            self.account.as_ref().map(|account| {
                catalogue
                    .accounts
                    .iter()
                    .filter(|profile| {
                        tenant_id.is_none_or(|tenant_id| {
                            profile.namespace
                                == CloudTerrastodonAccountNamespace::Entra { tenant_id }
                        }) && profile_matches_account_filter(profile, account)
                    })
                    .map(|profile| profile.id)
                    .collect()
            });
        catalogue
            .defaults
            .into_iter()
            .filter(|default| {
                tenant_id.is_none_or(|tenant_id| {
                    default.namespace == CloudTerrastodonAccountNamespace::Entra { tenant_id }
                }) && matching_accounts
                    .as_ref()
                    .is_none_or(|ids| ids.contains(&default.account_id))
            })
            .collect()
    }

    async fn load_defaults(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<CloudTerrastodonAccountDefault>> {
        let tenant_id = resolve_local_tenant_filter(self.tenant.as_ref(), executor).await?;
        let catalogue = load_visible_account_catalogue(executor)?;
        Ok(self.filter_defaults(catalogue, tenant_id))
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.load_defaults(executor).await?))
    }
}

impl Operation for AccountDefaultListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<CloudTerrastodonAccountDefault>;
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
        Box::pin(async move { self.load_defaults(&executor).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountDefaultListArgs);

cloud_terrastodon_registry::register_operation!(
    AccountDefaultListArgs,
    cli {
        ask_by_default: true,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;

    #[test]
    fn filters_defaults_by_tenant_and_account() -> Result<()> {
        let first_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let second_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let first_id: CloudTerrastodonAccountId = "20000000-0000-4000-8000-000000000001".parse()?;
        let second_id: CloudTerrastodonAccountId =
            "20000000-0000-4000-8000-000000000002".parse()?;
        let catalogue = CloudTerrastodonAccountCatalogue {
            accounts: vec![
                CloudTerrastodonAccountProfile::new(
                    first_id,
                    "first".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: first_tenant,
                    },
                ),
                CloudTerrastodonAccountProfile::new(
                    second_id,
                    "second".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: second_tenant,
                    },
                ),
            ],
            defaults: vec![
                CloudTerrastodonAccountDefault {
                    namespace: CloudTerrastodonAccountNamespace::Entra {
                        tenant_id: first_tenant,
                    },
                    account_id: first_id,
                },
                CloudTerrastodonAccountDefault {
                    namespace: CloudTerrastodonAccountNamespace::Entra {
                        tenant_id: second_tenant,
                    },
                    account_id: second_id,
                },
            ],
            ..Default::default()
        };

        let by_tenant = AccountDefaultListArgs {
            tenant: Some(second_tenant.into()),
            account: None,
        }
        .filter_defaults(catalogue.clone(), Some(second_tenant));
        assert_eq!(by_tenant.len(), 1);
        assert_eq!(by_tenant[0].account_id, second_id);

        let by_account = AccountDefaultListArgs {
            tenant: None,
            account: Some("first".parse()?),
        }
        .filter_defaults(catalogue, None);
        assert_eq!(by_account.len(), 1);
        assert_eq!(by_account[0].account_id, first_id);
        Ok(())
    }
}
