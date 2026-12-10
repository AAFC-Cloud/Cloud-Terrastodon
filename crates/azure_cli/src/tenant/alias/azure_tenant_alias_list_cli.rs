use super::AzureTenantAliasListOutput;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::resolve_local_account_filter;
use cloud_terrastodon_auth_cli::resolve_local_tenant_filter;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::list_tracked_tenant_aliases;
use cloud_terrastodon_azure::list_tracked_tenant_aliases_for;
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

/// Arguments for listing aliases for tracked Azure tenants.
#[derive(Facet, Debug, Clone, Default)]
pub struct AzureTenantAliasListArgs {
    /// Optional tracked tenant id or Cloud Terrastodon alias to filter by.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Filter aliases to the Entra tenant of this account ID or alias.
    /// Use --tenant to disambiguate aliases shared across tenants.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl Operation for AzureTenantAliasListArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureTenantAliasListOutput;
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
        Box::pin(async move { self.load(&executor).await })
    }
}

impl AzureTenantAliasListArgs {
    async fn load(self, executor: &CloudTerrastodonExecutor) -> Result<AzureTenantAliasListOutput> {
        let target_tenant = if let Some(account) = &self.account {
            let profile =
                resolve_local_account_filter(account, self.tenant.as_ref(), executor).await?;
            match profile.namespace {
                CloudTerrastodonAccountNamespace::Entra { tenant_id } => Some(tenant_id),
                _ => return Ok(AzureTenantAliasListOutput::ForTenant(Vec::new())),
            }
        } else if self.tenant.is_some() {
            resolve_local_tenant_filter(self.tenant.as_ref(), executor).await?
        } else if let Some(scope) = executor.account_scope() {
            let Some(tenant_id) = scope.tenant_id() else {
                return Ok(AzureTenantAliasListOutput::ForTenant(Vec::new()));
            };
            Some(tenant_id)
        } else {
            None
        };
        if let Some(tenant_id) = target_tenant {
            let mut aliases = list_tracked_tenant_aliases_for(tenant_id).await?;
            aliases.sort();
            Ok(AzureTenantAliasListOutput::ForTenant(aliases))
        } else {
            let aliases = list_tracked_tenant_aliases().await?;
            Ok(AzureTenantAliasListOutput::All(aliases))
        }
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.load(executor).await? {
            AzureTenantAliasListOutput::ForTenant(aliases) => Ok(CliOutput::facet(aliases)),
            AzureTenantAliasListOutput::All(aliases) => Ok(CliOutput::facet(aliases)),
        }
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantAliasListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantAliasListArgs,
    cli {
        ask_by_default: true,
    },
);
