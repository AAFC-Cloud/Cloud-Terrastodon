use facet::Facet;

/// Resource classes recognized by capability grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ResourceKind {
    LiveFileHandle,
    LiveStreamHandle,
    LivePlaybackHandle,
    Chat,
    ChatDraft,
    ChatContextDraft,
    Notebook,
    NotebookCell,
    PendingReview,
}

cloud_terrastodon_registry::register_thing!(ResourceKind);
