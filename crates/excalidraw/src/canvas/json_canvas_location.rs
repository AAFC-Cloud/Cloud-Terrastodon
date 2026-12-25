use super::canvas_discovery::online_only;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use same_file::Handle;
use std::fs;
use std::fs::File;
use std::path::Path;

/// The three kinds of local entries used in one explicit "Import with
/// images" operation. A companion is always relative to the held directory.
pub(super) enum JsonCanvasLocation<'a> {
    Drawing,
    Directory,
    Companion(&'a Handle),
}

impl JsonCanvasLocation<'_> {
    pub fn open(&self, path: &Path) -> Result<File> {
        let expected =
            fs::symlink_metadata(path).wrap_err_with(|| format!("Checking {}", path.display()))?;
        self.check(path, &expected)?;
        let file = self
            .open_local(path)
            .wrap_err_with(|| format!("Opening {}", path.display()))?;
        let actual = file.metadata()?;
        self.check(path, &actual)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            ensure!(
                actual.dev() == expected.dev() && actual.ino() == expected.ino(),
                "The companion location changed during import"
            );
        }
        if let Self::Companion(folder) = self {
            // Compare held handles, including volume and file index on
            // Windows. Checking only directory attributes misses a swap.
            let parent = path
                .parent()
                .ok_or_else(|| eyre!("Expected a companion folder"))?;
            let current = Handle::from_file(Self::Directory.open(parent)?)?;
            ensure!(
                &current == *folder,
                "The companion folder changed during import"
            );
        }
        Ok(file)
    }

    fn check(&self, path: &Path, info: &fs::Metadata) -> Result<()> {
        let directory = matches!(self, Self::Directory);
        let correct_kind = if directory {
            info.is_dir()
        } else {
            info.is_file()
        };
        ensure!(
            correct_kind && !info.file_type().is_symlink() && !online_only(info),
            "Expected a direct local {} at {}",
            if directory { "directory" } else { "file" },
            path.display()
        );
        Ok(())
    }

    #[cfg(windows)]
    fn open_local(&self, path: &Path) -> Result<File> {
        use std::fs::OpenOptions;
        use std::os::windows::fs::MetadataExt;
        use std::os::windows::fs::OpenOptionsExt;

        // https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;

        let mut options = OpenOptions::new();
        options.read(true);
        let mut flags = FILE_FLAG_OPEN_REPARSE_POINT;
        if matches!(self, Self::Directory) {
            // Hold the folder against rename. Leave ordinary file sharing
            // at the standard read/write/delete policy for other editors.
            options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
            flags |= FILE_FLAG_BACKUP_SEMANTICS;
        }
        let pin = options.custom_flags(flags).open(path)?;
        let info = pin.metadata()?;
        self.check(path, &info)?;
        if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 || info.is_dir() {
            return Ok(pin);
        }
        // A locally hydrated file can use a filter for ordinary reads.
        // Name surrogates and recall markers failed the check above. Let
        // the filter serve the data only if the opened identity still agrees.
        let readable = File::open(path)?;
        ensure!(
            Handle::from_file(pin)? == Handle::from_file(readable.try_clone()?)?,
            "The local image location changed during import"
        );
        Ok(readable)
    }

    #[cfg(unix)]
    fn open_local(&self, path: &Path) -> Result<File> {
        use rustix::fs::Mode;
        use rustix::fs::OFlags;
        use rustix::fs::open;
        use rustix::fs::openat;

        // Do not follow a raced symlink or wait for a pipe writer. Only a
        // digest-derived leaf can be opened relative to the held folder.
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
        let fd = match self {
            Self::Drawing => open(path, flags, Mode::empty())?,
            Self::Directory => open(path, flags | OFlags::DIRECTORY, Mode::empty())?,
            Self::Companion(folder) => {
                let leaf = path
                    .file_name()
                    .ok_or_else(|| eyre!("Missing companion filename"))?;
                openat(folder.as_file(), leaf, flags, Mode::empty())?
            }
        };
        Ok(File::from(fd))
    }

    #[cfg(not(any(unix, windows)))]
    fn open_local(&self, path: &Path) -> Result<File> {
        Ok(File::open(path)?)
    }
}
