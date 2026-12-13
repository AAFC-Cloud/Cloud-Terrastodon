use crate::Origin;
use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp::digest;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct Build {
    pub origin: Origin,
    pub manifest: Manifest,
    pub digest: String,
}

impl Build {
    pub fn inspect(path: &Path) -> Result<Self> {
        let path = path.canonicalize()?;
        let image = fs::read(&path)?;
        let manifest = Manifest::inspect(&image)?;
        manifest.verify_dependencies(path.parent().ok_or_else(|| eyre!("missing parent"))?)?;
        Ok(Self {
            origin: Origin::InPlace(path),
            manifest,
            digest: digest(&image),
        })
    }

    /// Freshly validate the entire bundle at admission, regardless of UI caches.
    pub fn verify(&self, current_host: &str) -> Result<()> {
        if let Some(path) = self.origin.executable() {
            let observed = Self::inspect(path)?;
            ensure!(
                observed.digest == self.digest && observed.manifest == self.manifest,
                "changed executable or registration {}",
                path.display()
            );
        } else {
            ensure!(
                current_host == self.digest,
                "this version of Cloud Terrastodon is absent"
            );
        }
        Ok(())
    }

    pub fn key(&self, id: &str) -> String {
        format!("{id}@{}", self.digest)
    }
}
