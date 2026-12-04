use eyre::Report;
use std::io;

/// Identify an unavailable listener without conflating it with timeouts,
/// decoding failures, or other errors from a running Ollama daemon.
pub fn ollama_connection_refused(report: &Report) -> bool {
    report.chain().any(|cause| {
        cause
            .downcast_ref::<io::Error>()
            .is_some_and(|error| error.kind() == io::ErrorKind::ConnectionRefused)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_refusal_preserves_other_failures() {
        let report = |kind| Report::new(io::Error::from(kind)).wrap_err("loading Ollama models");
        assert!(ollama_connection_refused(&report(
            io::ErrorKind::ConnectionRefused
        )));
        assert!(!ollama_connection_refused(&report(io::ErrorKind::TimedOut)));
        assert!(!ollama_connection_refused(&eyre::eyre!(
            "The response text mentions connection refused"
        )));
    }
}
