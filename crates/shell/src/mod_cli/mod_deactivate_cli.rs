use crate::mod_store;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::InventoryRow;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ModDeactivateArgs {
    /// Exact version keys from mod list.
    #[facet(figue::positional)]
    pub keys: Vec<String>,
}

impl ModDeactivateArgs {
    pub(super) fn run(self, _native: bool) -> Result<Vec<InventoryRow>> {
        eyre::ensure!(!self.keys.is_empty(), "specify at least one mod version");
        let mut edits = Vec::new();
        for key in self.keys {
            edits.push(Change::Deactivate(key));
        }
        Ok(mod_store()?.change(&edits)?.rows)
    }
}
