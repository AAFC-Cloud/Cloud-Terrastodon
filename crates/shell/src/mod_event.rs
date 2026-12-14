use crate::ModEventKind;
use facet::Facet;
use jiff::Timestamp;

/// One timestamped mod catalogue change returned by `mod event watch`.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct ModEvent {
    pub timestamp: Timestamp,
    pub kind: ModEventKind,
}

cloud_terrastodon_registry::register_thing!(ModEvent);
