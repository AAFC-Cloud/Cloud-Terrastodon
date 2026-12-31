use crate::AddProgress;
use crate::Origin;
use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp::file_digest;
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
        let manifest = Manifest::inspect_file(&path)?;
        let parent = path.parent().ok_or_else(|| eyre!("missing parent"))?;
        progress.include(&path)?;
        for name in manifest.dependencies.keys() {
            progress.include(&parent.join(name))?;
        }
        let digest = file_digest(&path)?;
        progress.update(
            &path.file_name().unwrap_or_default().to_string_lossy(),
            fs::metadata(&path)?.len(),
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
            let mut progress = AddProgress::new("Verifying installed files");
            report(&progress);
            let canonical = path.canonicalize()?;
            let observed_manifest = Manifest::inspect_file(&canonical)?;
            ensure!(
                observed_manifest == self.manifest,
                "changed executable or registration {}",
                path.display()
            );
            let parent = canonical.parent().ok_or_else(|| eyre!("missing parent"))?;
            progress.include(&canonical)?;
            for name in self.manifest.dependencies.keys() {
                progress.include(&parent.join(name))?;
            }
            let observed_digest = file_digest(&canonical)?;
            progress.update(
                &canonical.file_name().unwrap_or_default().to_string_lossy(),
                fs::metadata(&canonical)?.len(),
                true,
            );
            report(&progress);
            ensure!(
                observed_digest == self.digest,
                "changed executable or registration {}",
                path.display()
            );
            self.manifest
                .verify_dependencies_with_progress(parent, |file, bytes, complete| {
                    progress.update(file, bytes, complete);
                    report(&progress);
                })?;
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
