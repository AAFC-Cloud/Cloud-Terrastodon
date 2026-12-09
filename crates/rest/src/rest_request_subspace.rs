use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Action subspaces for [`crate::RestRequest`], distinguishing read-only HTTP
/// methods from potentially mutating HTTP methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[repr(u8)]
pub enum RestRequestSubspace {
    /// Issue a read-only HTTP request (`GET`, `HEAD`, or `OPTIONS`).
    ReadOnly,
    /// Issue a potentially mutating HTTP request (`POST`, `PUT`, `PATCH`, `DELETE`, etc.).
    Mutate,
}

impl ActionSubspace for RestRequestSubspace {}
