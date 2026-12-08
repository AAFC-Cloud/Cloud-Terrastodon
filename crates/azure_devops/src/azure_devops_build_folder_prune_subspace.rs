use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Action subspaces of [`crate::AzureDevOpsBuildFolderPruneRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureDevOpsBuildFolderPruneSubspace {
    /// Preview empty build definition folders without deleting them (`--dry-run`).
    DryRun,
    /// Inspect project build inventories and delete empty build definition folders.
    Prune,
}

impl ActionSubspace for AzureDevOpsBuildFolderPruneSubspace {}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildFolderPruneSubspace);
