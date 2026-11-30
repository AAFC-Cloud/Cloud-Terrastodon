use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Report;
use facet::Facet;
use jiff::ZonedDateTime;

/// Observe the host's current time in its system time zone.
#[derive(Debug, Facet)]
#[facet(deny_unknown_fields)]
pub(crate) struct OllamaCurrentTimeRequest {}

impl ExecutableRequest for OllamaCurrentTimeRequest {
    type Error = Report;
    type Output = ZonedDateTime;

    fn run<'a>(self, _: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
        Self::Output: 'a,
    {
        Box::pin(async { Ok(ZonedDateTime::now()) })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaCurrentTimeRequest);
cloud_terrastodon_registry_execution::register_executable_request!(
    OllamaCurrentTimeRequest => ZonedDateTime,
    effects = [Read]
);
