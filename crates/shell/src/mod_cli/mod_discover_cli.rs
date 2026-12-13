use crate::mod_store;
use cloud_terrastodon_mods::InventoryRow;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ModDiscoverArgs;

impl ModDiscoverArgs {
    pub(super) fn run(self, _native: bool) -> Result<Vec<InventoryRow>> {
        Ok(mod_store()?.discover()?.rows)
    }
}
