use crate::ArtifactFilePath;
use crate::StoredArtifact;
use crate::artifact_directory::ArtifactDirectory;
use crate::artifact_manifest::ArtifactManifest;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::fmt;
use std::path::Path;

/// Error context for an execution or decoding failure. Only a completed attempt
/// can provide a directory. Never derive a file access capability from log text.
#[derive(Clone, Debug)]
pub struct ArtifactFailure {
    pub message: String,
    directory: Option<ArtifactDirectory>,
}

impl ArtifactFailure {
    pub fn new(message: String, stored: Option<StoredArtifact>) -> Self {
        Self {
            message,
            directory: stored.map(|s| s.directory),
        }
    }

    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_ref().map(ArtifactDirectory::path)
    }

    pub fn checked_directory(&self) -> Result<&Path> {
        let directory = self
            .directory
            .as_ref()
            .ok_or_else(|| eyre!("No artifacts retained"))?;
        ensure!(
            directory.exists_checked()?,
            "Artifact directory no longer exists"
        );
        Ok(directory.path())
    }

    /// Only expose the attempt's own manifest, payload and declared files.
    pub fn files(&self) -> Result<Vec<ArtifactFilePath>> {
        let directory = self
            .directory
            .as_ref()
            .ok_or_else(|| eyre!("No artifacts retained"))?;
        let manifest = ArtifactFilePath::new("manifest.json")?;
        let bytes = directory.file(&manifest)?.preview(4 * 1024 * 1024)?;
        let data: ArtifactManifest = facet_json::from_slice(&bytes)?;
        let mut files = vec![manifest, ArtifactFilePath::new("payload.bin")?];
        for (folder, entries) in [("inputs", data.inputs), ("diagnostics", data.diagnostics)] {
            for entry in entries {
                files.push(ArtifactFilePath::new(format!(
                    "{folder}/{}",
                    entry.path.as_str()
                ))?);
            }
        }
        Ok(files)
    }

    /// Read only an explicitly selected file. The caller controls the preview limit.
    pub fn preview(&self, path: &ArtifactFilePath, limit: u64) -> Result<Vec<u8>> {
        ensure!(
            self.files()?.contains(path),
            "File is not part of this attempt"
        );
        let directory = self
            .directory
            .as_ref()
            .ok_or_else(|| eyre!("No artifacts retained"))?;
        directory.file(path)?.preview(limit)
    }

    /// Remove the directory in plain and Rust debug representations, including
    /// repeated references in report sections. Other error data can still be sensitive.
    pub fn without_directory(&self, text: &str) -> String {
        let Some(path) = self.directory() else {
            return text.to_owned();
        };
        let debug = format!("{path:?}");
        text.replace(&format!("; artifacts: {debug}"), "")
            .replace(debug.trim_matches('"'), "[redacted]")
            .replace(path.to_string_lossy().as_ref(), "[redacted]")
    }
}

impl fmt::Display for ArtifactFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(directory) = self.directory() {
            write!(f, "; artifacts: {directory:?}")?;
        }
        Ok(())
    }
}
