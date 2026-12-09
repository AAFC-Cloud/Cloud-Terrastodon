use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_gitea::GiteaTrackedTenant;
use cloud_terrastodon_gitea::list_tracked_tenants;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Facet, Debug, Clone)]
pub struct GiteaTenantListArgs {}

impl Operation for GiteaTenantListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<GiteaTrackedTenant>;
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
        Box::pin(async move { self.list(executor.cancellation()).await })
    }
}

impl GiteaTenantListArgs {
    async fn list(self, _cancellation: &CancellationScope) -> Result<Vec<GiteaTrackedTenant>> {
        list_tracked_tenants().await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.list(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaTenantListArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaTenantListArgs,
    cli {
        ask_by_default: true,
    },
);
