use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_gitea::GiteaInstanceUrl;
use cloud_terrastodon_gitea::GiteaTrackedTenant;
use cloud_terrastodon_gitea::add_tracked_tenant;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Facet, Debug, Clone)]
pub struct GiteaTenantAddArgs {
    /// Gitea instance URL to track.
    #[facet(figue::positional, proxy = String)]
    pub tenant: GiteaInstanceUrl,
}

impl Operation for GiteaTenantAddArgs {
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.add(executor.cancellation()).await })
    }
}

impl GiteaTenantAddArgs {
    async fn add(self, _cancellation: &CancellationScope) -> Result<GiteaTrackedTenant> {
        add_tracked_tenant(self.tenant).await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.add(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaTenantAddArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaTenantAddArgs,
    cli {
        ask_by_default: true,
    },
);
