use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_gitea::GiteaTenantArgument;
use cloud_terrastodon_gitea::GiteaTenantArgumentExt;
use cloud_terrastodon_gitea::GiteaTrackedTenant;
use cloud_terrastodon_gitea::get_tracked_tenant;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;

#[derive(Facet, Debug, Clone)]
pub struct GiteaTenantShowArgs {
    /// Tracked tenant URL or alias to show.
    #[facet(figue::positional, proxy = String)]
    pub tenant: GiteaTenantArgument<'static>,
}

impl Operation for GiteaTenantShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = GiteaTrackedTenant;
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
            let tenant_url = self.tenant.resolve(executor.cancellation()).await?;
            let Some(tenant) = get_tracked_tenant(&tenant_url).await? else {
                bail!("Tracked Gitea tenant '{}' was not found.", tenant_url);
            };
            Ok(tenant)
        })
    }
}

impl GiteaTenantShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaTenantShowArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaTenantShowArgs,
    cli {
        ask_by_default: true,
    },
);
