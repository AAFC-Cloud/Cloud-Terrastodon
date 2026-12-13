use eyre::{Result, bail};
use facet::Facet;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;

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

    // Read directory entries only. The user chooses which file to inspect.
    fn scan_in(directories: impl Iterator<Item = PathBuf>) -> Vec<Self> {
        directories
            .filter_map(|dir| fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if !path.extension()?.eq_ignore_ascii_case("exe") || !path.is_file() {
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
            if path.is_file() {
                return Ok(path);
            }
            bail!("Could not find a file at {input}.");
        }
        let name = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            path
        } else {
            PathBuf::from(format!("{input}.exe"))
        };
        // Resolve a bare name in PATH order, independent of the table's sort.
        directories.find_map(|dir| {
            let candidate = dir.join(&name);
            candidate.is_file().then_some(candidate)
        }).ok_or_else(|| eyre::eyre!("Could not find {input} on PATH. Browse for the executable or enter its full path."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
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
        Ok(())
    }
}
