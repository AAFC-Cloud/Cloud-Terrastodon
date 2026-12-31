use crate::NotebookDataStatus;
use crate::NotebookStore;
use crate::notebook_local_data::NotebookLocalData;
use eyre::Result;
use eyre::WrapErr;
use std::fs;
use std::io::Write;
use std::path::Path;
use tempfile::NamedTempFile;

/// Prepared under the journal lock. Drop before publication discards only
/// the temporary file, so validation and serialization cannot advance history.
pub(crate) struct NotebookDataWrite {
    temporary: NamedTempFile,
    pub status: NotebookDataStatus,
    pub errors: Vec<String>,
}

impl NotebookDataWrite {
    pub fn prepare(
        directory: &Path,
        data: &NotebookLocalData,
        errors: Vec<String>,
    ) -> Result<Self> {
        fs::create_dir_all(directory)?;
        let mut temporary = NamedTempFile::new_in(directory)?;
        let encoded = facet_json::to_string(data)?;
        temporary.write_all(encoded.as_bytes())?;
        temporary.as_file().sync_all()?;
        Ok(Self {
            temporary,
            status: NotebookDataStatus::read(data, encoded.len() as u64),
            errors,
        })
    }

    /// Keep the same synced file across Windows sharing violations. Retrying
    /// the enclosing transaction could append an execution event twice.
    pub fn publish(self, path: &Path) -> Result<(NotebookDataStatus, Vec<String>)> {
        let mut pending = Some(self.temporary);
        NotebookStore::retry_sharing(|| {
            if let Some(file) = pending.take()
                && let Err(error) = file.persist(path)
            {
                pending = Some(error.file);
                return Err(error.error);
            }
            Ok(())
        })
        .wrap_err("Replacing local notebook data")?;
        Ok((self.status, self.errors))
    }
}
