use crate::load_visible_account_catalogue;
use crate::profile_matches_account_filter;
use crate::resolve_local_tenant_filter;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountListEntry;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List registered account identities and their preferred sign-in sources.
#[derive(Debug, Clone, Default, Facet)]
pub struct AccountListArgs {
    /// Filter to Entra accounts belonging to this Azure tenant ID or tracked alias.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Filter to accounts matching this account UUID or alias.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl AccountListArgs {
    pub fn static_source_shape(&self) -> &'static Shape {
        <Vec<CloudTerrastodonAccountListEntry>>::SHAPE
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            self.execute(executor).invoke_approved_root().await?,
        ))
    }

    fn filter_catalogue(
        &self,
        catalogue: CloudTerrastodonAccountCatalogue,
        tenant_id: Option<AzureTenantId>,
    ) -> Vec<CloudTerrastodonAccountListEntry> {
        catalogue
            .accounts
            .into_iter()
            .filter(|profile| {
                tenant_id.is_none_or(|tenant_id| {
                    profile.namespace == CloudTerrastodonAccountNamespace::Entra { tenant_id }
                }) && self
                    .account
                    .as_ref()
                    .is_none_or(|account| profile_matches_account_filter(profile, account))
            })
            .map(CloudTerrastodonAccountListEntry::from)
            .collect()
    }
}

impl Operation for AccountListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<CloudTerrastodonAccountListEntry>;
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
        Box::pin(async move {
            let tenant_id = resolve_local_tenant_filter(self.tenant.as_ref(), &executor).await?;
            let catalogue = load_visible_account_catalogue(&executor)?;
            Ok(self.filter_catalogue(catalogue, tenant_id))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AccountListArgs);

cloud_terrastodon_registry::register_operation!(
    AccountListArgs,
    cli {
        ask_by_default: true,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;

    #[test]
    fn filters_accounts_by_tenant_and_account_selector() -> Result<()> {
        let first_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let second_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let first_id: CloudTerrastodonAccountId = "20000000-0000-4000-8000-000000000001".parse()?;
        let second_id: CloudTerrastodonAccountId =
            "20000000-0000-4000-8000-000000000002".parse()?;
        let pat_id: CloudTerrastodonAccountId = "20000000-0000-4000-8000-000000000003".parse()?;
        let catalogue = CloudTerrastodonAccountCatalogue {
            accounts: vec![
                CloudTerrastodonAccountProfile::new(
                    first_id,
                    "shared".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: first_tenant,
                    },
                ),
                CloudTerrastodonAccountProfile::new(
                    second_id,
                    "shared".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: second_tenant,
                    },
                ),
                CloudTerrastodonAccountProfile::new(
                    pat_id,
                    "devops-pat".parse()?,
                    CloudTerrastodonAccountCredential::AzureDevOpsPersonalAccessToken {
                        organization: "example".parse()?,
                    },
                ),
            ],
            ..Default::default()
        };

        // Account alias alone returns all matching accounts across tenants.
        let by_alias = AccountListArgs {
            tenant: None,
            account: Some("shared".parse()?),
        }
        .filter_catalogue(catalogue.clone(), None);
        assert_eq!(by_alias.len(), 2);

        // Tenant narrows to that Entra directory.
        let by_tenant = AccountListArgs {
            tenant: Some(second_tenant.into()),
            account: None,
        }
        .filter_catalogue(catalogue.clone(), Some(second_tenant));
        assert_eq!(by_tenant.len(), 1);
        assert_eq!(by_tenant[0].id, second_id);

        // Both tenant and account narrow shared alias to one account.
        let combined = AccountListArgs {
            tenant: Some(first_tenant.into()),
            account: Some("shared".parse()?),
        }
        .filter_catalogue(catalogue, Some(first_tenant));
        assert_eq!(combined.len(), 1);
        assert_eq!(combined[0].id, first_id);
        Ok(())
    }
}
