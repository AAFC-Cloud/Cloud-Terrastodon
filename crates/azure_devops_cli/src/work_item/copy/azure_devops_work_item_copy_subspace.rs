use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Execution modes for copying Azure DevOps work items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum AzureDevOpsWorkItemCopySubspace {
    /// Plan a work item copy without creating items or links (`--dry-run`).
    DryRun,
    /// Discover the source subtree and copy items into Azure DevOps.
    Copy,
    /// Resume a previously saved work item copy journal (`--resume`).
    Resume,
}

impl ActionSubspace for AzureDevOpsWorkItemCopySubspace {}
