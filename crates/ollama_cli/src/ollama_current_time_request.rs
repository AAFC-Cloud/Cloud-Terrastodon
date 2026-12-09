use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Report;
use facet::Facet;
use facet::Shape;
use jiff::ZonedDateTime;

/// Observe the host's current time in its system time zone.
#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
pub(crate) struct OllamaCurrentTimeRequest {}

impl Operation for OllamaCurrentTimeRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = ZonedDateTime;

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

    fn invoke<'a>(self, _: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
        Self::Output: 'a,
    {
        Box::pin(async { Ok(ZonedDateTime::now()) })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaCurrentTimeRequest);
cloud_terrastodon_registry::register_operation!(OllamaCurrentTimeRequest);
