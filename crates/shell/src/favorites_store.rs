use crate::FavoritesLibrary;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_pathing::roaming_data_directory;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::fs;
use std::fs::File;
use std::io::ErrorKind;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use tempfile::NamedTempFile;

/// A library and its stable sibling lock. Changing an editor draft never
/// touches disk. Only commit publishes a reviewed revision.
#[derive(Clone, Debug)]
pub struct FavoritesStore {
    directory: PathBuf,
}

impl Default for FavoritesStore {
    fn default() -> Self {
        Self::for_demo_scope(None)
    }
}

impl FavoritesStore {
    pub fn for_demo_scope(account: Option<CloudTerrastodonAccountId>) -> Self {
        let root = roaming_data_directory().join("favorites");
        Self::new(match account {
            Some(id) => root.join("demo").join(id.to_string()),
            None => root,
        })
    }

    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn read(&self) -> Result<FavoritesLibrary> {
        match fs::read(self.directory.join("library.json")) {
            Ok(bytes) => FavoritesLibrary::decode(&bytes),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(FavoritesLibrary::default()),
            Err(error) => Err(error).wrap_err("Reading favorites"),
        }
    }

    fn open_lock(&self) -> Result<File> {
        File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.directory.join("library.lock"))
            .wrap_err("Opening the favorites lock")
    }

    pub fn load(&self) -> Result<FavoritesLibrary> {
        // A roaming profile can deliver the library without its sibling lock.
        // Keep first use read-only while still locking every existing document.
        let lock = match File::open(self.directory.join("library.lock")) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                if !self.directory.join("library.json").try_exists()? {
                    return Ok(FavoritesLibrary::default());
                }
                self.open_lock()?
            }
            Err(error) => return Err(error).wrap_err("Opening the favorites read lock"),
        };
        lock.lock_shared()
            .wrap_err("Acquiring the favorites read lock")?;
        self.read()
    }

    pub fn commit(&self, draft: FavoritesLibrary) -> Result<FavoritesLibrary> {
        fs::create_dir_all(&self.directory).wrap_err("Creating the favorites directory")?;
        let lock = self.open_lock()?;
        lock.lock().wrap_err("Acquiring the favorites write lock")?;
        let current = self.read()?;
        let next = draft.committed(current.revision())?;
        let mut temporary = NamedTempFile::new_in(&self.directory)?;
        temporary.write_all(&next.encode()?)?;
        temporary.as_file().sync_all()?;
        let path = self.directory.join("library.json");
        let mut retries = 5;
        loop {
            match temporary.persist(&path) {
                Ok(_) => return Ok(next),
                Err(error)
                    if cfg!(windows)
                        && retries > 0
                        && matches!(error.error.raw_os_error(), Some(5 | 32 | 33)) =>
                {
                    // Keep the same lock, bytes and revision across a Windows sharing violation.
                    temporary = error.file;
                    retries -= 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(error.error).wrap_err("Replacing the favorites library"),
            }
        }
    }

    pub fn read_import(path: &Path) -> Result<FavoritesLibrary> {
        FavoritesLibrary::decode(&fs::read(path).wrap_err("Reading the selected favorites file")?)
    }

    /// Export to a new file without allowing a path to replace the active library.
    pub fn write_export(&self, path: &Path, library: &FavoritesLibrary) -> Result<()> {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if self.directory.exists() {
            ensure!(
                !same_file::is_same_file(directory, &self.directory)?,
                "Choose an export destination outside the favorites store"
            );
        }
        let mut temporary = NamedTempFile::new_in(directory)?;
        temporary.write_all(&library.encode()?)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(path)
            .map_err(|error| error.error)
            .wrap_err("Saving favorites export. Choose a new file name.")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FavoriteFolderId;
    use crate::NavigationAddress;
    use tempfile::tempdir;

    #[test]
    fn favorites_round_trip_after_restart_with_conflict_and_undo() -> Result<()> {
        let root = tempdir()?;
        let dir = root.path().join("favorites");
        let store = FavoritesStore::new(dir.clone());
        let fresh = store.load()?;
        assert!(!dir.exists());
        let (draft, parent) = fresh.add_folder(FavoriteFolderId::Bar, "Reviews")?;
        let (draft, id) = draft.add(parent, "Notebooks", NavigationAddress::Notebooks)?;
        let (draft, second) = draft.add(
            parent,
            "Request",
            "https://dev.azure.com/example/Synthetic%20Project/_workitems/edit/42".parse()?,
        )?;
        assert_eq!(store.commit(draft)?.revision(), 1);
        drop(store);
        let file = dir.join("library.json");
        let before = fs::read(&file)?;
        let restored_dir = root.path().join("roamed");
        fs::create_dir(&restored_dir)?;
        fs::copy(&file, restored_dir.join("library.json"))?;
        let restored = FavoritesStore::new(restored_dir.clone()).load()?;
        assert_eq!(restored.favorite(id).unwrap().name, "Notebooks");
        assert!(restored_dir.join("library.lock").is_file());
        assert_eq!(fs::read(restored_dir.join("library.json"))?, before);
        assert!(!String::from_utf8_lossy(&before).contains("ct notebook"));
        let store = FavoritesStore::new(dir);
        let library = store.load()?;
        assert_eq!(library.parent(id.into()), Some(parent));
        assert_eq!(library.matches(&NavigationAddress::Notebooks), &[id]);
        assert!(library.favorite(second).is_some());
        assert!(store.commit(fresh).is_err());
        assert_eq!(before, fs::read(&file)?);
        let removed = store.commit(library.remove(&[parent.into()], true)?)?;
        let restored = store.commit(removed.restoring(&library)?)?;
        assert_eq!(restored.revision(), 3);
        assert_eq!(restored.folder(parent), library.folder(parent));
        assert!(restored.restoring(&library).is_err());
        fs::write(&file, b"interrupted")?;
        assert!(store.load().is_err());
        assert!(store.commit(restored).is_err());
        assert_eq!(fs::read(&file)?, b"interrupted");
        Ok(())
    }

    #[test]
    fn favorites_simultaneous_writers_publish_once_and_demo_stays_separate() -> Result<()> {
        let root = tempdir()?;
        let store = FavoritesStore::new(root.path().join("regular"));
        let demo = FavoritesStore::new(root.path().join("demo"));
        let first = store
            .load()?
            .add(
                FavoriteFolderId::Other,
                "First",
                NavigationAddress::Organizations,
            )?
            .0;
        let second = store
            .load()?
            .add(
                FavoriteFolderId::Other,
                "Second",
                NavigationAddress::Notebooks,
            )?
            .0;
        let outcomes = std::thread::scope(|scope| {
            let a = scope.spawn(|| store.commit(first));
            let b = scope.spawn(|| store.commit(second));
            [a.join().unwrap(), b.join().unwrap()]
        });
        assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
        assert_eq!(store.load()?.revision(), 1);
        assert!(
            demo.load()?
                .list(Some(FavoriteFolderId::Other), "")?
                .is_empty()
        );
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn favorites_blocked_replace_preserves_previous_bytes_and_revision() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let root = tempdir()?;
        let store = FavoritesStore::new(root.path().to_owned());
        let current = store.commit(FavoritesLibrary::default())?;
        let path = root.path().join("library.json");
        let before = fs::read(&path)?;
        let deny_delete = File::options().read(true).share_mode(1).open(&path)?;
        let next = current.add_folder(FavoriteFolderId::Bar, "Review")?.0;
        assert!(store.commit(next.clone()).is_err());
        drop(deny_delete);
        assert_eq!(fs::read(&path)?, before);
        assert_eq!(store.commit(next)?.revision(), 2);
        Ok(())
    }

    #[test]
    fn favorites_export_remaps_the_subtree_and_never_overwrites() -> Result<()> {
        let root = tempdir()?;
        let store = FavoritesStore::new(root.path().join("library"));
        let (library, folder) = store.load()?.add_folder(FavoriteFolderId::Bar, "Reviews")?;
        let (library, item) = library.add(folder, "Locations", NavigationAddress::Notebooks)?;
        let (library, other) = library.add(
            FavoriteFolderId::Other,
            "Excluded",
            NavigationAddress::Organizations,
        )?;
        let path = root.path().join("selection.json");
        let export = library.export(Some(folder))?;
        store.write_export(&path, &export)?;
        assert!(store.write_export(&path, &library).is_err());
        let import = FavoritesStore::read_import(&path)?;
        assert!(import.favorite(other).is_none());
        let (merged, mapping) = library.merge(&import, None)?;
        assert_ne!(mapping[&item.into()], item.into());
        assert_ne!(mapping[&folder.into()], folder.into());
        assert_eq!(merged.duplicates().len(), 1);
        assert_eq!(
            merged.parent(mapping[&item.into()]),
            mapping[&folder.into()].folder()
        );
        Ok(())
    }
}
