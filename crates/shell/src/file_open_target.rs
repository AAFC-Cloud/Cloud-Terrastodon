use crate::FileOpenMode;
use crate::file_path_normalization::absolute;
use crate::file_path_normalization::identity;
use crate::file_path_normalization::protect;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use same_file::Handle;
use std::fs::File;
use std::fs::OpenOptions;
use std::path::Path;
use std::path::PathBuf;

/// Pin the original file or the creation directory across approval.
pub(crate) struct FileOpenTarget {
    path: PathBuf,
    parent: Handle,
    existing: Option<Handle>,
    mode: FileOpenMode,
}
impl FileOpenTarget {
    pub(crate) fn pin(path: &Path, mode: FileOpenMode, store: &Path) -> Result<Self> {
        absolute(path)?;
        let exists = path.try_exists()?;
        let path = if exists {
            let canonical = path.canonicalize()?;
            absolute(&canonical)?;
            protect(&canonical, store)?;
            ensure!(
                mode != FileOpenMode::CreateNew,
                "Refusing to overwrite existing file in create-new mode: {}",
                path.display()
            );
            ensure!(canonical.metadata()?.is_file(), "Expected a regular file");
            canonical
        } else {
            ensure!(
                mode != FileOpenMode::Read,
                "File does not exist: {}",
                path.display()
            );
            let canonical = path
                .parent()
                .ok_or_else(|| eyre!("Missing parent"))?
                .canonicalize()?
                .join(path.file_name().ok_or_else(|| eyre!("Missing name"))?);
            absolute(&canonical)?;
            protect(&canonical, store)?;
            canonical
        };
        let parent = Handle::from_path(path.parent().ok_or_else(|| eyre!("Missing parent"))?)?;
        let existing = exists.then(|| Handle::from_path(&path)).transpose()?;
        Ok(Self {
            path,
            parent,
            existing,
            mode,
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
            required_rights: self.mode.rights(),
            revoked: false,
            label: None,
        })
    }
    pub(crate) fn open(&self, store: &Path) -> Result<File> {
        let parent = self.path.parent().ok_or_else(|| eyre!("Missing parent"))?;
        let check_parent = || -> Result<()> {
            ensure!(
                Handle::from_path(parent)? == self.parent
                    && identity(&parent.canonicalize()?)? == identity(parent)?,
                "Authorized parent changed"
            );
            Ok(())
        };
        check_parent()?;
        self.verify_store(store)?;
        let mut options = OpenOptions::new();
        options
            .read(true)
            .write(matches!(
                self.mode,
                FileOpenMode::Write | FileOpenMode::CreateNew
            ))
            .append(self.mode == FileOpenMode::Append)
            .create_new(self.mode == FileOpenMode::CreateNew || self.existing.is_none());
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Readers share read/write/delete with editors. Writers share read/write but pin the name.
            options.share_mode(if self.mode == FileOpenMode::Read {
                1 | 2 | 4
            } else {
                1 | 2
            });
        }
        // No truncation or payload before verifying both the pin and current binding.
        let file = options.open(&self.path)?;
        let actual = Handle::from_file(file.try_clone()?)?;
        check_parent()?;
        let current = self.path.canonicalize()?;
        ensure!(
            file.metadata()?.is_file()
                && self.existing.as_ref().is_none_or(|old| old == &actual)
                && actual == Handle::from_path(&self.path)?
                && identity(&current)? == identity(&self.path)?,
            "Authorized file identity changed"
        );
        protect(&current, store)?;
        if self.mode != FileOpenMode::Read {
            #[cfg(windows)]
            let links = winapi_util::file::information(&file)?.number_of_links();
            #[cfg(unix)]
            let links = {
                use std::os::unix::fs::MetadataExt;
                file.metadata()?.nlink()
            };
            #[cfg(any(windows, unix))]
            ensure!(links == 1, "Cannot grant writes through hard links");
        }
        Ok(file)
    }
}
