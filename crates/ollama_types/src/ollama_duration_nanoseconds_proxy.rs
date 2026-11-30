use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::time::Duration;

/// Optional chat timing as an integer count of nanoseconds on the Ollama wire.
#[derive(Facet)]
#[facet(transparent)]
pub(crate) struct OllamaDurationNanosecondsProxy(Option<u64>);

impl From<OllamaDurationNanosecondsProxy> for Option<Duration> {
    fn from(value: OllamaDurationNanosecondsProxy) -> Self {
        value.0.map(Duration::from_nanos)
    }
}

impl TryFrom<&Option<Duration>> for OllamaDurationNanosecondsProxy {
    type Error = eyre::Report;

    fn try_from(value: &Option<Duration>) -> Result<Self> {
        Ok(Self(
            value
                .map(|duration| u64::try_from(duration.as_nanos()))
                .transpose()
                .wrap_err("Ollama timing exceeds the supported nanosecond range")?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_nanosecond_precision_and_checks_the_wire_range() -> Result<()> {
        let wire = Some(1_000_000_007);
        let duration = Option::<Duration>::from(OllamaDurationNanosecondsProxy(wire));
        assert_eq!(duration, Some(Duration::new(1, 7)));
        assert_eq!(OllamaDurationNanosecondsProxy::try_from(&duration)?.0, wire);

        let maximum = Duration::from_nanos(u64::MAX);
        assert_eq!(
            OllamaDurationNanosecondsProxy::try_from(&Some(maximum))?.0,
            Some(u64::MAX)
        );
        assert!(
            OllamaDurationNanosecondsProxy::try_from(&Some(maximum + Duration::from_nanos(1)))
                .is_err()
        );
        Ok(())
    }
}
