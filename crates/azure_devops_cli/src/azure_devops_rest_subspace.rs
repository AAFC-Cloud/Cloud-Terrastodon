use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Execution modes for raw Azure DevOps REST requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum AzureDevOpsRestSubspace {
    /// Issue a read-only HTTP request (`--method GET`, `HEAD`, or `OPTIONS`).
    ReadOnly,
    /// Issue a potentially mutating HTTP request (`POST`, `PUT`, `PATCH`, `DELETE`, etc.).
    Mutate,
}

impl ActionSubspace for AzureDevOpsRestSubspace {}
