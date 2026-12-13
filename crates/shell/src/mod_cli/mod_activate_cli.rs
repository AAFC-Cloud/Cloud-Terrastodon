use crate::mod_store;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::InventoryRow;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ModActivateArgs {
    /// Exact version keys from mod list.
    #[facet(figue::positional)]
    pub keys: Vec<String>,
    /// Deselect these exact builds as part of the replacement.
    #[facet(figue::named, default)]
    pub replace: Vec<String>,
}

impl ModActivateArgs {
    pub(super) fn run(self, _native: bool) -> Result<Vec<InventoryRow>> {
        eyre::ensure!(!self.keys.is_empty(), "specify at least one mod version");
        let mut edits = self
            .replace
            .into_iter()
            .map(Change::Deactivate)
            .collect::<Vec<_>>();
        for key in self.keys {
            edits.push(Change::Activate(key));
        }
        Ok(mod_store()?.change(&edits)?.rows)
    }
}
