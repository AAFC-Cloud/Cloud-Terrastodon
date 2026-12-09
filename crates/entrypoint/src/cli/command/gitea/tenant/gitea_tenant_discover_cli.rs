use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_gitea::GiteaLoginsListRequest;
use cloud_terrastodon_gitea::GiteaTrackedTenant;
use cloud_terrastodon_gitea::discover_and_track_tenants;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

#[derive(Facet, Debug, Clone)]
pub struct GiteaTenantDiscoverArgs {}

impl Operation for GiteaTenantDiscoverArgs {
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
        ActionSubspaceSpec::new(
            &[Effect::Read, Effect::Write],
            [action_subspace_ref::<GiteaLoginsListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { discover_and_track_tenants(&executor).await })
    }
}

impl GiteaTenantDiscoverArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaTenantDiscoverArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaTenantDiscoverArgs,
    cli {
        ask_by_default: true,
    },
);
