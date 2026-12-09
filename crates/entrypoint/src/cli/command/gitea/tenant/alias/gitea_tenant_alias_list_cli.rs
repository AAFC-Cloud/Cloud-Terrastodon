use super::GiteaTenantAliasListOutput;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_gitea::GiteaTenantArgument;
use cloud_terrastodon_gitea::GiteaTenantArgumentExt;
use cloud_terrastodon_gitea::list_tracked_tenant_aliases;
use cloud_terrastodon_gitea::list_tracked_tenant_aliases_for;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Facet, Debug, Clone)]
pub struct GiteaTenantAliasListArgs {
    /// Optional tracked tenant URL or alias to filter by.
    #[facet(figue::named)]
    pub tenant: Option<GiteaTenantArgument<'static>>,
}

impl Operation for GiteaTenantAliasListArgs {
    type Subspace = SingleActionSubspace;
    type Output = GiteaTenantAliasListOutput;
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
            if let Some(tenant) = self.tenant {
                let tenant_url = tenant.resolve(executor.cancellation()).await?;
                let mut aliases = list_tracked_tenant_aliases_for(&tenant_url).await?;
                aliases.sort();
                Ok(GiteaTenantAliasListOutput::ForTenant(aliases))
            } else {
                let aliases = list_tracked_tenant_aliases().await?;
                Ok(GiteaTenantAliasListOutput::AllTenants(aliases))
            }
        })
    }
}

impl GiteaTenantAliasListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaTenantAliasListArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaTenantAliasListArgs,
    cli {
        ask_by_default: true,
    },
);
