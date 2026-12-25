use eyre::Context;
use eyre::Result;
use eyre::ensure;
use std::fs;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tempfile::NamedTempFile;

/// Immutable, content-addressed original images shared by local revisions.
/// No imported file ID, URL or document path is used as a filename.
#[derive(Clone, Debug)]
pub struct CanvasAssets {
    pub directory: PathBuf,
}

impl CanvasAssets {
    pub(super) fn path(&self, digest: &str) -> Result<PathBuf> {
        let digest = blake3::Hash::from_hex(digest).wrap_err("Invalid canvas asset digest")?;
        Ok(self.directory.join(digest.to_hex().as_str()))
    }

    pub fn read(&self, digest: &str) -> Result<Vec<u8>> {
        let bytes = fs::read(self.path(digest)?)
            .wrap_err_with(|| format!("Missing original image {digest}"))?;
        ensure!(
            blake3::hash(&bytes).to_hex().as_str() == digest,
            "Original canvas image {digest} failed integrity verification"
        );
        Ok(bytes)
    }

    pub(super) fn store(&self, bytes: &[u8]) -> Result<String> {
        let digest = blake3::hash(bytes).to_hex().to_string();
        let path = self.path(&digest)?;
        fs::create_dir_all(&self.directory)?;
        if path.try_exists()? {
            self.read(&digest)?;
            return Ok(digest);
        }
        let mut file = NamedTempFile::new_in(&self.directory)?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(path) {
            Ok(_) => {}
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
                self.read(&digest)?;
            }
            Err(error) => return Err(error.error.into()),
        }
        Ok(digest)
    }
}

/// Use a flushed sibling temporary for atomic writes. User-supplied destinations
/// always use create-only publication. Only CT-owned mutable state can replace.
pub(super) fn publish(
    path: &Path,
    replace: bool,
    write: impl FnOnce(&mut NamedTempFile) -> Result<()>,
) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(parent)
        .wrap_err_with(|| format!("Opening destination directory {}", parent.display()))?;
    write(&mut file)?;
    file.as_file().sync_all()?;
    let result = if replace {
        file.persist(path)
    } else {
        file.persist_noclobber(path)
    };
    result
        .map_err(|e| e.error)
        .wrap_err_with(|| format!("Publishing {}", path.display()))?;
    Ok(())
}
