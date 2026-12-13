use crate::mod_store;
use cloud_terrastodon_ctmp::ModDescriptor;
use eyre::Result;
use facet::Facet;

#[derive(Debug, Clone, Facet)]
pub struct ModInspectArgs {
    #[facet(figue::positional)]
    pub key: String,
}

impl ModInspectArgs {
    pub(super) fn run(self, _native: bool) -> Result<ModDescriptor> {
        Ok(mod_store()?
            .snapshot()?
            .catalogue
            .resolve(&self.key)?
            .1
            .clone())
    }
}
