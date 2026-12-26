use eyre::Context;
use eyre::Result;
use std::io::Error;
use std::path::Path;
use std::thread;
use std::time::Duration;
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
    publish(file, path, false)
}

fn retryable_rename(error: &Error, path: &Path, replace: bool) -> bool {
    // Win32 [ERROR_SHARING_VIOLATION](https://learn.microsoft.com/windows/win32/debug/system-error-codes--0-499-).
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_ACCESS_DENIED: i32 = 5;
    // MoveFileExW reports a reader of the temporary sibling as 32,
    // but can report 5 for a reader of the existing destination.
    // Only retry 5 when replacing a writable CT-managed record.
    // Never change permissions or retry a denied export this way.
    cfg!(windows)
        && match error.raw_os_error() {
            Some(ERROR_SHARING_VIOLATION) => true,
            Some(ERROR_ACCESS_DENIED) if replace => path
                .metadata()
                .is_ok_and(|m| m.is_file() && !m.permissions().readonly()),
            _ => false,
        }
}

/// On Windows a reader that does not share deletion can briefly prevent
/// a rename. Keep ownership of the prepared sibling and retry only the
/// move. Never replay the write or change a create-only export to replace.
/// Publication is the synchronous commit step. A tracked operation's
/// cancellation deferral includes these retries on its blocking worker.
/// Back off for about half a second in total. Longer locks must surface
/// the final I/O error so the user can recover.
fn publish(mut file: TempPath, path: &Path, replace: bool) -> Result<()> {
    let mut delays = [4, 8, 16, 32, 64, 128, 256].into_iter();
    loop {
        let result = if replace {
            file.persist(path)
        } else {
            file.persist_noclobber(path)
        };
        let Err(error) = result else { return Ok(()) };
        if retryable_rename(&error.error, path, replace)
            && let Some(ms) = delays.next()
        {
            tracing::debug!(
                os_error = ?error.error.raw_os_error(),
                replace,
                delay_ms = ms,
                "Retrying a canvas file rename"
            );
            file = error.path;
            thread::sleep(Duration::from_millis(ms));
            continue;
        }
        return Err(error.error).wrap_err_with(|| format!("Publishing {}", path.display()));
    }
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
    publish(file.into_temp_path(), path, replace)
}

#[cfg(all(test, windows))]
mod tests {
    use super::publish;
    use super::publish_atomic;
    use super::publish_output;
    use super::retryable_rename;
    use super::stage_output;
    use eyre::Result;
    use std::fs;
    use std::fs::File;
    use std::fs::OpenOptions;
    use std::io::Error;
    use std::io::ErrorKind;
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    use std::panic;
    use std::path::Path;
    use std::thread;
    use std::time::Duration;

    fn hold_rename(path: &Path) -> Result<File> {
        // FILE_SHARE_READ | FILE_SHARE_WRITE. Deliberately withhold
        // FILE_SHARE_DELETE, as a reader may do while inspecting new files.
        Ok(OpenOptions::new().read(true).share_mode(1 | 2).open(path)?)
    }

    #[test]
    fn a_brief_windows_reader_does_not_drop_a_prepared_edit() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("head.json");
        fs::write(&path, b"previous head")?;
        let mut prepared = 0;
        thread::scope(|scope| {
            publish_atomic(&path, true, |file| {
                prepared += 1;
                file.write_all(b"next head")?;
                file.as_file().sync_all()?;
                let reader = hold_rename(file.path())?;
                let target = &path;
                scope.spawn(move || {
                    thread::sleep(Duration::from_millis(60));
                    assert_eq!(fs::read(target).unwrap(), b"previous head");
                    drop(reader);
                });
                Ok(())
            })
        })?;
        assert_eq!(prepared, 1);
        assert_eq!(fs::read(&path)?, b"next head");
        Ok(())
    }

    #[test]
    fn a_brief_reader_of_the_existing_head_can_finish_before_replacement() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("head.json");
        fs::write(&path, b"old")?;
        let output = stage_output(&path, |file| Ok(file.write_all(b"new")?))?;
        let reader = hold_rename(&path)?;
        // Observe an actual refused rename before starting the timer.
        // Slow temporary file creation cannot hide an unlocked destination.
        let refused = output.persist(&path).unwrap_err();
        assert!(retryable_rename(&refused.error, &path, true), "{refused}");
        assert_eq!(fs::read(&path)?, b"old");
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(60));
                drop(reader);
            });
            publish(refused.path, &path, true)
        })?;
        assert_eq!(fs::read(&path)?, b"new");
        Ok(())
    }

    #[test]
    fn access_denied_does_not_retry_a_read_only_head_or_a_create_only_export() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("head.json");
        fs::write(&path, b"old")?;
        let denied = || Error::from_raw_os_error(5);
        // An existing export commonly reports AlreadyExists. Check the
        // access-denied decision separately without depending on a
        // machine-specific ACL or changing the directory's permissions.
        assert!(!retryable_rename(&denied(), &path, false));

        let original = path.metadata()?.permissions();
        let mut readonly = original.clone();
        readonly.set_readonly(true);
        fs::set_permissions(&path, readonly)?;
        let result = panic::catch_unwind(|| {
            let would_retry = retryable_rename(&denied(), &path, true);
            let replacement = publish_atomic(&path, true, |file| Ok(file.write_all(b"new")?));
            (would_retry, replacement, path.metadata())
        });
        let restored = fs::set_permissions(&path, original);
        let (would_retry, replacement, after) =
            result.unwrap_or_else(|cause| panic::resume_unwind(cause));
        restored?;
        assert!(!would_retry);
        assert!(after?.permissions().readonly());
        let refused = replacement.unwrap_err();
        let error = refused.downcast_ref::<Error>().unwrap();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied, "{refused:#}");
        assert_eq!(fs::read(&path)?, b"old");
        Ok(())
    }

    #[test]
    fn a_persistent_sharing_violation_preserves_the_previous_head() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("head.json");
        fs::write(&path, b"previous head")?;
        for destination in [false, true] {
            let mut reader = None;
            let error = publish_atomic(&path, true, |file| {
                file.write_all(b"next head")?;
                reader = Some(hold_rename(if destination { &path } else { file.path() })?);
                Ok(())
            })
            .unwrap_err();
            drop(reader);
            let code = error.downcast_ref::<Error>().unwrap().raw_os_error();
            assert!(
                code == Some(32) || (destination && code == Some(5)),
                "{error:#}"
            );
            assert!(error.to_string().contains("head.json"));
            assert_eq!(fs::read(&path)?, b"previous head");
        }
        Ok(())
    }

    #[test]
    fn an_export_keeps_create_only_semantics_if_another_writer_wins() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("drawing.svg");
        let output = stage_output(&path, |file| Ok(file.write_all(b"export")?))?;
        let reader = hold_rename(&output)?;
        let result = thread::scope(|scope| {
            let target = &path;
            scope.spawn(move || {
                thread::sleep(Duration::from_millis(60));
                fs::write(target, b"other writer").unwrap();
                drop(reader);
            });
            publish_output(output, &path)
        });
        let error = result.unwrap_err();
        assert_eq!(
            error.downcast_ref::<Error>().unwrap().kind(),
            ErrorKind::AlreadyExists,
            "{error:#}"
        );
        assert_eq!(fs::read(&path)?, b"other writer");
        Ok(())
    }
}
