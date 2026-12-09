use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantAlias;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::add_tracked_tenant;
use cloud_terrastodon_azure::add_tracked_tenant_aliases;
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

/// Arguments for adding a tracked Azure tenant.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantAddArgs {
    /// Tenant id (GUID) to track.
    #[facet(figue::positional, proxy = String)]
    pub tenant_id: AzureTenantId,

    /// One or more aliases to associate with the tracked tenant.
    #[facet(figue::named, default)]
    pub alias: Vec<String>,
}

impl Operation for AzureTenantAddArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureTenantId;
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.add().await })
    }
}

impl AzureTenantAddArgs {
    async fn add(self) -> Result<AzureTenantId> {
        let aliases = self
            .alias
            .into_iter()
            .map(AzureTenantAlias::try_new)
            .collect::<Result<Vec<_>>>()?;
        let tenant = add_tracked_tenant(self.tenant_id).await?;
        if !aliases.is_empty() {
            add_tracked_tenant_aliases(tenant, &aliases).await?;
        }

        Ok(tenant)
    }

    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.add().await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantAddArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantAddArgs,
    cli {
        ask_by_default: true,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use facet::Facet;

    #[derive(Facet, Debug)]
    struct ParseArgs {
        #[facet(flatten)]
        args: AzureTenantAddArgs,
    }

    #[test]
    fn parses_repeated_alias_flags() {
        let parsed: ParseArgs = figue::from_slice(&[
            "00000000-0000-0000-0000-000000000000",
            "--alias",
            "Prod",
            "--alias",
            "Dev",
        ])
        .unwrap();

        assert_eq!(parsed.args.alias, vec!["Prod".to_owned(), "Dev".to_owned()]);
    }
}
