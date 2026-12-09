use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_gitea::GiteaTenantAlias;
use cloud_terrastodon_gitea::GiteaTenantArgument;
use cloud_terrastodon_gitea::GiteaTenantArgumentExt;
use cloud_terrastodon_gitea::remove_tracked_tenant_aliases;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Facet, Debug, Clone)]
pub struct GiteaTenantAliasRemoveArgs {
    /// Tracked tenant URL or alias.
    #[facet(figue::named, proxy = String)]
    pub tenant: GiteaTenantArgument<'static>,

    /// One or more aliases to remove.
    #[facet(figue::positional)]
    pub aliases: Vec<GiteaTenantAlias>,
}

impl Operation for GiteaTenantAliasRemoveArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<GiteaTenantAlias>;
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

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let tenant_url = self.tenant.resolve(executor.cancellation()).await?;
            remove_tracked_tenant_aliases(&tenant_url, &self.aliases).await
        })
    }
}

impl GiteaTenantAliasRemoveArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaTenantAliasRemoveArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaTenantAliasRemoveArgs,
    cli {
        ask_by_default: true,
    },
);
