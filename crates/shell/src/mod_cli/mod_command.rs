use super::ModActivateArgs;
use super::ModAddArgs;
use super::ModDeactivateArgs;
use super::ModDiscoverArgs;
use super::ModEventArgs;
use super::ModInspectArgs;
use super::ModListArgs;
use super::ModPermitArgs;
use super::ModPruneArgs;
use super::ModRemoveArgs;
use super::ModRevokeArgs;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ModCommand {
    /// List known versions, permits and selected builds.
    List(ModListArgs),
    /// Show the registration for an exact mod-id@digest.
    Inspect(ModInspectArgs),
    /// Register an executable without granting permission.
    Add(ModAddArgs),
    /// Find changed builds of known executables on PATH and at their source paths.
    Discover(ModDiscoverArgs),
    /// Permit exact versions, optionally activating them in the same transaction.
    Permit(ModPermitArgs),
    /// Select permitted builds and optionally replace conflicting selections.
    Activate(ModActivateArgs),
    /// Deselect versions without forgetting permits.
    Deactivate(ModDeactivateArgs),
    /// Forget permits and deselect these versions.
    Revoke(ModRevokeArgs),
    /// Forget external registrations without deleting files.
    Remove(ModRemoveArgs),
    /// Remove stale unselected registrations whose files are no longer present.
    Prune(ModPruneArgs),
    /// Observe local catalogue changes.
    Event(ModEventArgs),
}
