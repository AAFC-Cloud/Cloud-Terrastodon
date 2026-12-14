use facet::Facet;

/// One Vox invocation owns one ordered channel. The RPC response confirms
/// delivery of a terminal event. A closed channel alone is not success.
#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum AudioEvent {
    Batch(Vec<Result<String, String>>),
    Diagnostic(String),
    Progress { items: u64, bytes: u64 },
    Completed,
    Cancelled,
    Failed(String),
}
