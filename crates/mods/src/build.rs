use crate::AddProgress;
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
        Self::inspect_with_progress(path, "Checking files", &mut |_| {})
    }

    pub fn inspect_with_progress(
        path: &Path,
        phase: &'static str,
        report: &mut dyn FnMut(&AddProgress),
    ) -> Result<Self> {
        let mut progress = AddProgress::new(phase);
        report(&progress);
        let path = path.canonicalize()?;
        let image = fs::read(&path)?;
        let manifest = Manifest::inspect(&image)?;
        let parent = path.parent().ok_or_else(|| eyre!("missing parent"))?;
        progress.include(&path)?;
        for name in manifest.dependencies.keys() {
            progress.include(&parent.join(name))?;
        }
        let digest = digest(&image);
        progress.update(
            &path.file_name().unwrap_or_default().to_string_lossy(),
            image.len() as u64,
            true,
        );
        report(&progress);
        manifest.verify_dependencies_with_progress(parent, |file, bytes, complete| {
            progress.update(file, bytes, complete);
            report(&progress);
        })?;
        Ok(Self {
            origin: Origin::InPlace(path),
            manifest,
            digest,
        })
    }

    /// Freshly validate the entire bundle at admission, regardless of UI caches.
    pub fn verify(&self, current_host: &str) -> Result<()> {
        self.verify_with_progress(current_host, &mut |_| {})
    }

    pub(crate) fn verify_with_progress(
        &self,
        current_host: &str,
        report: &mut dyn FnMut(&AddProgress),
    ) -> Result<()> {
        if let Some(path) = self.origin.executable() {
            let observed = Self::inspect_with_progress(path, "Verifying installed files", report)?;
            ensure!(
                observed.digest == self.digest && observed.manifest == self.manifest,
                "changed executable or registration {}",
                path.display()
            );
        } else {
            ensure!(
                current_host == self.digest,
                "unavailable in this version of Cloud Terrastodon"
            );
        }
        Ok(())
    }

    pub fn key(&self, id: &str) -> String {
        format!("{id}@{}", self.digest)
    }
}
