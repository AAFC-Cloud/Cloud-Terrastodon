use facet::Facet;

/// Controls raw artifact persistence, reuse, and payload redaction for an operation.
///
/// This policy is independent of cache validity and execution success. Select
/// it before beginning an attempt, including before writing adjacent inputs.
/// The store itself never inspects or redacts payloads; transport and command
/// wrappers enforce payload redaction for [`Self::Redacted`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum ArtifactRetention {
    /// Persist inputs when staged, and payloads, diagnostics, and metadata when
    /// an attempt is finished. Permit reuse after successful decoding when fresh.
    /// Zero cache validity still retains these artifacts but prevents reuse.
    Full,
    /// Bypass artifact reads, input staging, outcome retention, and publication
    /// while preserving full transport, status, and decoding diagnostics.
    ///
    /// Use this for transient or streaming operations that should not write raw
    /// files into the artifact store.
    Disabled,
    /// Bypass all artifact persistence and redact sensitive request/response
    /// bodies, command arguments, and process output from diagnostics and
    /// errors. Non-secret transport causes, HTTP status codes, and process exit
    /// statuses are still preserved.
    ///
    /// Invalid states that would redact diagnostics while persisting raw files
    /// to disk are unrepresentable because redaction implies no artifact
    /// retention.
    Redacted,
}

impl ArtifactRetention {
    /// Whether this policy stages inputs and writes outcome artifacts to disk.
    pub const fn retains_artifacts(self) -> bool {
        matches!(self, Self::Full)
    }

    /// Whether transport and command wrappers must redact potentially sensitive
    /// payloads from diagnostics and failure reports.
    pub const fn redacts_payloads(self) -> bool {
        matches!(self, Self::Redacted)
    }
}

cloud_terrastodon_registry::register_thing!(ArtifactRetention);
