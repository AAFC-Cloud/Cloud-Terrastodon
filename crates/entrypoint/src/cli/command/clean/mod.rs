use crate::noninteractive::clean;
use cloud_terrastodon_cache::WorkCache;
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

/// Remove generated artifacts from previous runs.
#[derive(Facet, Debug, Clone, Default)]
pub struct CleanArgs;

impl CleanArgs {
    pub async fn invoke(self, cache: &WorkCache, cancellation: &CancellationScope) -> Result<()> {
        clean(cache, cancellation).await?;
        Ok(())
    }
}

impl Operation for CleanArgs {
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
        ActionSubspaceSpec::leaf(&[Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let cache = executor.cache()?;
            self.invoke(cache, executor.cancellation()).await
        })
    }
}

cloud_terrastodon_registry::register_thing!(CleanArgs);

cloud_terrastodon_registry::register_operation!(
    CleanArgs,
    cli {
        ask_by_default: true,
    },
);
