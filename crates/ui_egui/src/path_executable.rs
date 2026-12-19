use eyre::Result;
use eyre::bail;
use eyre::eyre;
use facet::Facet;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

#[cfg(windows)]
const EXECUTABLE_EXTENSIONS: [&str; 3] = ["exe", "cmd", "bat"];

#[derive(Facet)]
pub(crate) struct PathExecutable {
    pub name: String,
    pub path: String,
}

impl PathExecutable {
    fn directories() -> impl Iterator<Item = PathBuf> {
        let path = env::var_os("PATH").unwrap_or_default();
        let mut seen = HashSet::new();
        env::split_paths(&path)
            .filter(|dir| dir.is_absolute() && seen.insert(dir.clone()))
            .collect::<Vec<_>>()
            .into_iter()
    }

    pub fn scan() -> Vec<Self> {
        Self::scan_in(Self::directories())
    }

    fn is_executable(path: &Path) -> bool {
        #[cfg(windows)]
        if !Self::has_executable_extension(path) {
            return false;
        }
        let Ok(metadata) = path.metadata() else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                return false;
            }
        }
        metadata.is_file()
    }

    #[cfg(windows)]
    fn has_executable_extension(path: &Path) -> bool {
        path.extension().is_some_and(|suffix| {
            EXECUTABLE_EXTENSIONS
                .iter()
                .any(|ext| suffix.eq_ignore_ascii_case(ext))
        })
    }

    // Only inspect metadata until the user chooses a build.
    fn scan_in(directories: impl Iterator<Item = PathBuf>) -> Vec<Self> {
        directories
            .filter_map(|dir| fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !Self::is_executable(&path) {
                    return None;
                }
                Some(Self {
                    name: entry.file_name().into_string().ok()?,
                    path: path.to_str()?.to_owned(),
                })
            })
            .collect()
    }

    pub fn resolve(input: &str) -> Result<PathBuf> {
        Self::resolve_in(input, Self::directories())
    }

    fn resolve_in(input: &str, mut directories: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
        let input = input.trim().trim_matches('"');
        if input.is_empty() {
            bail!("Choose an executable first.");
        }
        let path = PathBuf::from(input);
        if path.is_absolute() || path.components().count() > 1 {
            if Self::is_executable(&path) {
                return Ok(path);
            }
            bail!("Could not find an executable at {input}.");
        }
        #[cfg(windows)]
        let names = if Self::has_executable_extension(&path) {
            vec![path]
        } else {
            EXECUTABLE_EXTENSIONS
                .map(|ext| PathBuf::from(format!("{input}.{ext}")))
                .to_vec()
        };
        #[cfg(not(windows))]
        let names = [path];
        // Resolve a bare name in PATH order, independent of the table's sort.
        directories
            .find_map(|dir| {
                names
                    .iter()
                    .map(|name| dir.join(name))
                    .find(|file| Self::is_executable(file))
            })
            .ok_or_else(|| eyre!("Could not find {input} on PATH. Enter the full executable path."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn preserves_path_precedence_and_explicit_choices() -> Result<()> {
        let root = tempfile::tempdir()?;
        let first = root.path().join("z tools");
        let last = root.path().join("a");
        fs::create_dir_all(first.join("folder.exe"))?;
        fs::create_dir(&last)?;
        fs::write(first.join("readme.txt"), "")?;
        for dir in [&first, &last] {
            fs::write(dir.join("my.tool.exe"), "not a program")?;
        }
        let dirs = || [first.clone(), root.path().join("missing"), last.clone()].into_iter();
        let rows = PathExecutable::scan_in(dirs());
        assert_eq!(rows.len(), 2);
        for name in ["my.tool", "my.tool.exe"] {
            assert_eq!(
                PathExecutable::resolve_in(name, dirs())?,
                first.join("my.tool.exe")
            );
        }
        let quoted = format!(" \"{}\" ", rows[1].path);
        assert_eq!(
            PathExecutable::resolve_in(&quoted, dirs())?,
            last.join("my.tool.exe")
        );
        assert!(PathExecutable::resolve_in("absent", dirs()).is_err());
        fs::write(first.join("helper.CMD"), "")?;
        fs::write(last.join("helper.exe"), "")?;
        fs::write(last.join("script.bat"), "")?;
        assert_eq!(PathExecutable::scan_in(dirs()).len(), 5);
        assert_eq!(
            PathExecutable::resolve_in("helper", dirs())?,
            first.join("helper.cmd")
        );
        assert_eq!(
            PathExecutable::resolve_in("script.bat", dirs())?,
            last.join("script.bat")
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn unix_scan_and_resolution_require_executable_files() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir()?;
        let tool = root.path().join("my.tool");
        fs::write(&tool, "")?;
        fs::write(root.path().join("disabled.exe"), "")?;
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755))?;
        let dirs = || std::iter::once(root.path().to_owned());
        let rows = PathExecutable::scan_in(dirs());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "my.tool");
        assert_eq!(PathExecutable::resolve_in("my.tool", dirs())?, tool);
        assert!(PathExecutable::resolve_in("disabled.exe", dirs()).is_err());
        Ok(())
    }
}
