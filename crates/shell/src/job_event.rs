use crate::JobEventKind;
use facet::Facet;
use jiff::Timestamp;

/// One timestamped job change. `index` is the number of stream items observed
/// when the event occurred, so callers can resume with `--after`.
#[derive(Debug, Clone, Facet)]
pub struct JobEvent {
    pub index: u64,
    pub timestamp: Timestamp,
    pub kind: JobEventKind,
}

cloud_terrastodon_registry::register_thing!(JobEvent);
