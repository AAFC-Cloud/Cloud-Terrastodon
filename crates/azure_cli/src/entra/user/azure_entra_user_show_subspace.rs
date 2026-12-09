use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Execution modes for showing an Entra user record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum AzureEntraUserShowSubspace {
    /// Fetch standard directory attributes for the user.
    Summary,
    /// Fetch extended directory attributes (`--deep`).
    Deep,
}

impl ActionSubspace for AzureEntraUserShowSubspace {}
