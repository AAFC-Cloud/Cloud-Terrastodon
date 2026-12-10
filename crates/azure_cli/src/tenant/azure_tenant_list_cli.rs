use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::resolve_local_account_filter;
use cloud_terrastodon_auth_cli::resolve_local_tenant_filter;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::AzureTenantListEntry;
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

/// Arguments for listing tracked Azure tenants.
#[derive(Facet, Debug, Clone, Default)]
pub struct AzureTenantListArgs {
    /// Filter to this Azure tenant ID or tracked alias.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Filter to the Entra tenant associated with this account ID or alias.
    /// Use --tenant to disambiguate aliases shared across tenants.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl Operation for AzureTenantListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureTenantListEntry>;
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
            let entries =
                AzureTenantListEntry::list(executor.cancellation(), executor.account_scope())
                    .await?;
            if let Some(account) = &self.account {
                let profile =
                    resolve_local_account_filter(account, self.tenant.as_ref(), &executor).await?;
                let CloudTerrastodonAccountNamespace::Entra { tenant_id } = profile.namespace
                else {
                    return Ok(Vec::new());
                };
                return Ok(Self::filter_by_tenant(entries, tenant_id));
            }
            if let Some(tenant_id) =
                resolve_local_tenant_filter(self.tenant.as_ref(), &executor).await?
            {
                return Ok(Self::filter_by_tenant(entries, tenant_id));
            }
            Ok(entries)
        })
    }
}

impl AzureTenantListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.clone().execute(executor).await?))
    }

    fn filter_by_tenant(
        mut entries: Vec<AzureTenantListEntry>,
        tenant_id: AzureTenantId,
    ) -> Vec<AzureTenantListEntry> {
        entries.retain(|entry| entry.tenant_id == tenant_id);
        entries
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantListArgs,
    cli {
        ask_by_default: true,
    },
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_optional_account_and_tenant_flags_and_filters_tenants() -> Result<()> {
        let parsed: AzureTenantListArgs =
            figue::from_slice(&["--account", "example-user", "--tenant", "personal"])
                .into_result()?
                .get();
        assert_eq!(parsed.account, Some("example-user".parse()?));
        assert_eq!(parsed.tenant, Some("personal".parse()?));

        let first: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let second: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let filtered = AzureTenantListArgs::filter_by_tenant(
            vec![
                AzureTenantListEntry {
                    tenant_id: first,
                    aliases: Vec::new(),
                    default_account: None,
                },
                AzureTenantListEntry {
                    tenant_id: second,
                    aliases: Vec::new(),
                    default_account: None,
                },
            ],
            second,
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].tenant_id, second);
        Ok(())
    }
}
