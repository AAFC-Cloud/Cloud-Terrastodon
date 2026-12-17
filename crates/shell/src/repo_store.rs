use crate::RepoLocationRecord;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tempfile::NamedTempFile;
/// Keep checkout.txt and repo-NAME.txt readable across upgrades.
pub struct RepoStore {
    directory: PathBuf,
}
const DEFAULT: &str = "cloud-terrastodon";
impl RepoStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }
    fn location_file(name: &str) -> Result<String> {
        eyre::ensure!(
            (1..=64).contains(&name.len())
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
            "Use a repository name containing letters, numbers, hyphens or underscores"
        );
        if name.eq_ignore_ascii_case(DEFAULT) {
            return Ok("checkout.txt".into());
        }
        Ok(format!("repo-{}.txt", name.to_ascii_lowercase()))
    }

    fn validate(name: &str, path: &Path) -> Result<PathBuf> {
        let root = git_root(path)?;
        if name.eq_ignore_ascii_case(DEFAULT) {
            return checkout(&root);
        }
        Ok(root)
    }
    pub fn show(&self, name: &str) -> Result<PathBuf> {
        let text = fs::read_to_string(self.directory.join(Self::location_file(name)?))
            .wrap_err_with(|| format!("Configure {name} with repo set PATH --name {name}"))?;
        Self::validate(name, Path::new(&text))
            .wrap_err_with(|| format!("Update {name} with repo set PATH --name {name}"))
    }
    pub fn set(&self, name: &str, path: &Path) -> Result<PathBuf> {
        let file = self.directory.join(Self::location_file(name)?);
        let root = Self::validate(name, path)?;
        fs::create_dir_all(&self.directory)?;
        let mut temp = NamedTempFile::new_in(&self.directory)?;
        temp.write_all(
            root.to_str()
                .ok_or_else(|| eyre::eyre!("Expected UTF-8 checkout path"))?
                .as_bytes(),
        )?;
        temp.as_file().sync_all()?;
        temp.persist(file).map_err(|e| e.error)?;
        Ok(root)
    }
    pub fn list(&self) -> Result<Vec<RepoLocationRecord>> {
        let mut rows = Vec::new();
        if !self.directory.try_exists()? {
            return Ok(rows);
        }
        for item in fs::read_dir(&self.directory)? {
            let item = item?;
            let file = item.file_name();
            let Some(file) = file.to_str() else { continue };
            let name = if file == "checkout.txt" {
                DEFAULT
            } else if let Some(name) = file
                .strip_prefix("repo-")
                .and_then(|n| n.strip_suffix(".txt"))
            {
                name
            } else {
                continue;
            };
            rows.push(RepoLocationRecord {
                name: name.into(),
                path: fs::read_to_string(item.path())?.into(),
            });
        }
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(rows)
    }
}
pub(crate) fn git_root(path: &Path) -> Result<PathBuf> {
    let root = path.canonicalize()?;
    let git = root.join(".git");
    ensure!(
        git.is_file() || git.is_dir(),
        "Expected a Git checkout or worktree at {}",
        root.display()
    );
    Ok(root)
}

pub(crate) fn checkout(path: &Path) -> Result<PathBuf> {
    let root = path.canonicalize()?;
    ensure!(
        root.join("Cargo.toml").is_file()
            && root.join("crates/shell/src/lib.rs").is_file()
            && root.join("crates/ui_egui/src/lib.rs").is_file(),
        "Expected the Cloud Terrastodon workspace root"
    );
    Ok(root)
}

#[test]
fn configured_aliases_require_roots() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = RepoStore::new(dir.path().join("config"));
    assert!(store.show(DEFAULT).is_err());
    assert!(store.set("work", dir.path()).is_err());
    fs::create_dir(dir.path().join(".git"))?;
    assert!(store.set(DEFAULT, dir.path()).is_err());
    assert!(store.set("../bad", dir.path()).is_err());
    store.set("work", dir.path())?;
    assert_eq!(store.show("WORK")?, dir.path().canonicalize()?);
    assert_eq!(store.list()?.len(), 1);
    Ok(())
}
