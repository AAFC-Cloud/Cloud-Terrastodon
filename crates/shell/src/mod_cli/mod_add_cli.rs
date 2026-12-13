use crate::mod_store;
use cloud_terrastodon_mods::InventoryRow;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ModAddArgs {
    #[facet(figue::positional)]
    pub executable: std::path::PathBuf,
    /// Track the existing location instead of creating a managed copy.
    #[facet(figue::named, default)]
    pub in_place: bool,
    /// Pin the reviewed executable SHA-256. Required in composed calls.
    #[facet(figue::named, default)]
    pub digest: Option<String>,
}

impl ModAddArgs {
    pub(super) fn run(self, native: bool) -> Result<Vec<InventoryRow>> {
        eyre::ensure!(
            native || self.digest.is_some(),
            "composed mod add needs the reviewed --digest"
        );
        Ok(mod_store()?
            .add(&self.executable, self.in_place, self.digest.as_deref())?
            .rows)
    }
}
