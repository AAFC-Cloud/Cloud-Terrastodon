use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Action subspaces for `ct outage investigate`, separating read-only DNS and
/// Azure correlation from invocations that write JSON investigation artifacts
/// to `--output-dir`.
#[derive(Facet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum OutageInvestigateSubspace {
    /// Resolve DNS and inspect matching Azure network resources without
    /// writing artifacts to disk. Omit `--output-dir` to stay in this
    /// read-only subspace.
    ReadOnly,
    /// Resolve DNS, inspect matching Azure network resources, and write JSON
    /// investigation artifacts under `--output-dir`.
    WriteArtifacts,
}

impl ActionSubspace for OutageInvestigateSubspace {}
