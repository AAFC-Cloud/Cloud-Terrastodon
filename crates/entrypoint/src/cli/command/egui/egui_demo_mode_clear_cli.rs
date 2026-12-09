use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_config::EguiConfig;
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

/// Clear account isolation for the next GUI launch.
#[derive(Debug, Clone, Facet)]
pub struct EguiDemoModeClearArgs {}

impl EguiDemoModeClearArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        let mut config = EguiConfig::load().await?;
        config.set_demo_account(None);
        cancellation
            .deferred("clearing the GUI demo account", |_| config.save())
            .await
    }
}

impl Operation for EguiDemoModeClearArgs {
    type Subspace = SingleActionSubspace;
    type Output = ();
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
        Box::pin(async move { self.invoke(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(EguiDemoModeClearArgs);

cloud_terrastodon_registry::register_operation!(
    EguiDemoModeClearArgs,
    cli {
        ask_by_default: true,
    },
);
