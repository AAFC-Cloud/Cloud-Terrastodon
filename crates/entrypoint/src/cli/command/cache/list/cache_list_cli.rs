use cloud_terrastodon_cache::CacheInventoryEntry;
use cloud_terrastodon_cache::CacheInventorySelection;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;

/// List execution artifact identities and their selected observation timestamps.
#[derive(Facet, Debug, Clone)]
pub struct CacheListArgs {}

impl CacheListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<()> {
        let entries = self.execute(executor).await?;
        println!(
            "{}",
            facet_json::to_string_pretty(&entries).wrap_err("serializing cache inventory")?
        );
        Ok(())
    }
}

impl Operation for CacheListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<CacheInventoryEntry>;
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
            let mut entries = executor.cache()?.inventory(executor.cancellation()).await?;
            entries.sort_by_key(|entry| {
                std::cmp::Reverse(match &entry.selection {
                    CacheInventorySelection::Selected(freshness) => Some(freshness.observed_at),
                    CacheInventorySelection::Absent | CacheInventorySelection::Invalid { .. } => {
                        None
                    }
                })
            });
            Ok(entries)
        })
    }
}

cloud_terrastodon_registry::register_thing!(CacheListArgs);

cloud_terrastodon_registry::register_operation!(
    CacheListArgs,
    cli {
        ask_by_default: true,
    },
);
