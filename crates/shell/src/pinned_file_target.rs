use crate::file_list_target::FileListTarget;
use crate::file_open_target::FileOpenTarget;
use eyre::Result;
use std::path::Path;

/// A filesystem path pinned across authorization review until command execution.
pub(crate) enum PinnedFileTarget {
    Open(Box<FileOpenTarget>),
    List(Box<FileListTarget>),
}

impl PinnedFileTarget {
    pub(crate) fn verify_store(&self, store: &Path) -> Result<()> {
        match self {
            Self::Open(target) => target.verify_store(store),
            Self::List(target) => target.verify_store(store),
        }
    }
}
