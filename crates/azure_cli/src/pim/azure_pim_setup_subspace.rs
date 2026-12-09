use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Execution modes for inspecting Cloud Terrastodon PIM setup guidance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum AzurePimSetupSubspace {
    /// Emit registration guidance for an explicit `--client-id` without Graph discovery.
    ClientId,
    /// Discover the PIM app registration and verify its Microsoft Graph scopes.
    Discover,
}

impl ActionSubspace for AzurePimSetupSubspace {}
