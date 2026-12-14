use facet::Facet;

/// One observable change in a shell job's retained stream.
#[derive(Debug, Clone, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum JobEventKind {
    /// An item was appended to the stream. The payload stays behind the
    /// existing stream handle so watching by ID cannot disclose it.
    Item { index: u64 },
    /// The producer reported progress counters.
    Progress { items: u64, bytes: u64 },
    /// The producer completed normally.
    Completed,
    /// The producer stopped because it was cancelled.
    Cancelled,
    /// The producer stopped with an error.
    Failed { error: String },
}

cloud_terrastodon_registry::register_thing!(JobEventKind);
