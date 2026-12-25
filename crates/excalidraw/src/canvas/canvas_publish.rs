use eyre::Context;
use eyre::Result;
use std::path::Path;
use teamy_cancellation::CancellationScope;
use tempfile::NamedTempFile;
use tempfile::TempPath;

/// Keep preparation interruptible. Standalone library callers can complete
/// synchronously. A tracked job must still be active before the first write.
/// The callback owns just the synchronous write, with no nested requests.
pub(super) fn publish_when_ready<T>(
    scope: Option<&CancellationScope>,
    reason: &'static str,
    write: impl FnOnce() -> Result<T>,
) -> Result<T> {
    match scope {
        Some(scope) => scope.with_deferral(reason, |_| write()),
        None => write(),
    }
}

fn temporary_sibling(path: &Path) -> Result<NamedTempFile> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    NamedTempFile::new_in(parent)
        .wrap_err_with(|| format!("Opening destination directory {}", parent.display()))
}

/// Prepare a durable, create-only export beside the selected destination.
/// Close each file before staging the next, even on very large canvases.
/// Dropping an unfinished batch releases only the unpublished temporaries.
pub(super) fn stage_output(
    next_to: &Path,
    write: impl FnOnce(&mut NamedTempFile) -> Result<()>,
) -> Result<TempPath> {
    let mut file = temporary_sibling(next_to)?;
    write(&mut file)?;
    file.as_file().sync_all()?;
    Ok(file.into_temp_path())
}

pub(super) fn publish_output(file: TempPath, path: &Path) -> Result<()> {
    file.persist_noclobber(path)
        .map_err(|e| e.error)
        .wrap_err_with(|| format!("Publishing {}", path.display()))
}

/// CT-owned records and disposable previews need atomic visibility.
/// Durable records sync inside the write callback. Disposable previews
/// skip that cost. Exports use separate, create-only publication.
pub(super) fn publish_atomic(
    path: &Path,
    replace: bool,
    write: impl FnOnce(&mut NamedTempFile) -> Result<()>,
) -> Result<()> {
    let mut file = temporary_sibling(path)?;
    write(&mut file)?;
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
