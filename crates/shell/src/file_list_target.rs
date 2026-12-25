use crate::FileListEntry;
use crate::file_path_normalization::absolute;
use crate::file_path_normalization::identity;
use crate::file_path_normalization::protect;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ResourceCapabilityRight as Right;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use eyre::Result;
use eyre::ensure;
use jiff::Timestamp;
use same_file::Handle;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

/// Pin an authorized directory across review until `files list` reads it.
pub(crate) struct FileListTarget {
    path: PathBuf,
    directory: Handle,
}

impl FileListTarget {
    pub(crate) fn pin(path: &Path, store: &Path) -> Result<Self> {
        absolute(path)?;
        ensure!(
            path.try_exists()?,
            "Directory does not exist: {}",
            path.display()
        );
        let canonical = path.canonicalize()?;
        absolute(&canonical)?;
        protect(&canonical, store)?;
        ensure!(
            canonical.metadata()?.is_dir(),
            "Expected a directory: {}",
            path.display()
        );
        let directory = Handle::from_path(&canonical)?;
        Ok(Self {
            path: canonical,
            directory,
        })
    }

    pub(crate) fn verify_store(&self, store: &Path) -> Result<()> {
        protect(&self.path, store)
    }

    pub(crate) fn descriptor(&self) -> Result<ResourceDescriptor> {
        Ok(ResourceDescriptor {
            kind: ResourceKind::LiveFileHandle,
            id: identity(&self.path)?.to_string_lossy().into_owned(),
            owner: CallerPrincipal::Human,
            live_handle_id: None,
            generation: 0,
            rights: Vec::new(),
            required_rights: vec![Right::Read],
            revoked: false,
            label: None,
        })
    }

    pub(crate) fn list(
        &self,
        extension: Option<&str>,
        recursive: bool,
        store: &Path,
        scope: &CancellationScope,
    ) -> Result<Vec<FileListEntry>> {
        scope.bail_if_cancelled()?;
        let current = self.path.canonicalize()?;
        ensure!(
            Handle::from_path(&self.path)? == self.directory
                && current.metadata()?.is_dir()
                && identity(&current)? == identity(&self.path)?,
            "Authorized directory identity changed"
        );
        self.verify_store(store)?;
        let root_identity = identity(&self.path)?;

        let mut pending = vec![self.path.clone()];
        let mut entries = Vec::new();
        while let Some(dir) = pending.pop() {
            scope.bail_if_cancelled()?;
            if protect(&dir, store).is_err() || !identity(&dir)?.starts_with(&root_identity) {
                continue;
            }
            for item in fs::read_dir(&dir)? {
                scope.bail_if_cancelled()?;
                let item = item?;
                let entry_path = item.path();
                let meta = fs::symlink_metadata(&entry_path)?;
                let is_link = is_symlink_or_junction(&meta);

                if protect(&entry_path, store).is_err() {
                    continue;
                }
                if is_link {
                    // Never follow symlinks or junctions outside the authorized directory
                    // or into protected configuration, and never recurse through links.
                    let Ok(resolved) = entry_path.canonicalize() else {
                        continue;
                    };
                    if protect(&resolved, store).is_err()
                        || !identity(&resolved)?.starts_with(&root_identity)
                    {
                        continue;
                    }
                }

                let is_dir = meta.is_dir();
                if recursive && is_dir && !is_link {
                    pending.push(entry_path.clone());
                }

                let ext = (!is_dir)
                    .then(|| {
                        entry_path
                            .extension()
                            .map(|value| value.to_string_lossy().into_owned())
                    })
                    .flatten();
                if let Some(wanted) = extension
                    && (is_dir
                        || !ext
                            .as_deref()
                            .is_some_and(|e| e.eq_ignore_ascii_case(wanted)))
                {
                    continue;
                }

                let size_bytes = if is_dir { 0 } else { meta.len() };
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|time| Timestamp::try_from(time).ok());
                entries.push(FileListEntry {
                    path: readable_path(&entry_path),
                    name: item.file_name().to_string_lossy().into_owned(),
                    extension: ext,
                    size_bytes,
                    modified,
                    is_dir,
                });
            }
        }
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(entries)
    }
}

fn is_symlink_or_junction(meta: &fs::Metadata) -> bool {
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt;
        file_type.is_symlink_dir() || file_type.is_symlink_file()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn readable_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(text) = path.to_str()
            && text.len() < 248
        {
            if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{unc}"));
            }
            if let Some(stripped) = text.strip_prefix(r"\\?\") {
                return PathBuf::from(stripped);
            }
        }
    }
    path.to_path_buf()
}
