use crate::GiteaLogin;
use arbitrary::Arbitrary;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_command::CommandBuilder;
use cloud_terrastodon_command::CommandKind;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::time::Duration;

/// Inspect non-secret local tea login metadata without querying a service.
#[derive(Debug, Clone, Copy, Arbitrary, Facet)]
pub struct GiteaLoginsListRequest;

impl InvalidatesOwnCacheKey for GiteaLoginsListRequest {}

impl HasCacheKey for GiteaLoginsListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_components(["tea", "logins", "list"])?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for GiteaLoginsListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<GiteaLogin>;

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
        Self::Output: 'a,
    {
        Box::pin(async move {
            // This is explicit local-profile inspection. Service requests use
            // the executor's configured account snapshot, never this ambient list.
            CommandBuilder::new(CommandKind::Gitea)
                .cancellation_safe()
                .args(["logins", "list", "--output", "json"])
                .cache(self.cache_key()?)
                .run_with_artifacts(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(GiteaLoginsListRequest);
cloud_terrastodon_registry::register_arbitrary!(GiteaLoginsListRequest);
cloud_terrastodon_registry::register_operation!(GiteaLoginsListRequest);
