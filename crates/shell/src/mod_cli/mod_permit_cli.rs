use crate::mod_store;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::InventoryRow;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ModPermitArgs {
    /// Exact version keys from mod list.
    #[facet(figue::positional)]
    pub keys: Vec<String>,
    /// Select all permitted versions in the same transaction.
    #[facet(figue::named, default)]
    pub activate: bool,
}

impl ModPermitArgs {
    pub(super) fn run(self, _native: bool) -> Result<Vec<InventoryRow>> {
        eyre::ensure!(!self.keys.is_empty(), "specify at least one mod version");
        let mut edits = Vec::new();
        for key in self.keys {
            edits.push(Change::Permit(key.clone()));
            if self.activate {
                edits.push(Change::Activate(key));
            }
        }
        Ok(mod_store()?.change(&edits)?.rows)
    }
}
