use crate::mod_store;
use cloud_terrastodon_mods::InventoryRow;
use eyre::Result;
use facet::Facet;

/// Remove stale unselected registrations whose files are no longer present.
#[derive(Debug, Clone, Facet)]
pub struct ModPruneArgs;

impl ModPruneArgs {
    pub(super) fn run(self, _native: bool) -> Result<Vec<InventoryRow>> {
        Ok(mod_store()?.prune()?.rows)
    }
}
