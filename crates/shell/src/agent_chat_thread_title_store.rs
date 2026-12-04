use crate::AgentChatThreadId;
use crate::AgentChatThreadTitle;
use crate::AgentChatThreadTitleOwner;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::TryLockError;
use std::io::ErrorKind;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::path::PathBuf;
use tempfile::Builder;
use tempfile::NamedTempFile;

/// Allows one user's CLI and running windows to update only live thread titles.
#[derive(Debug, Clone)]
pub struct AgentChatThreadTitleStore {
    directory: PathBuf,
}

impl AgentChatThreadTitleStore {
    const OWNER_FILE: &str = "owner.lock";
    const UPDATE_FILE: &str = "title.lock";
    const TITLE_FILE: &str = "title";

    pub fn app_home() -> Self {
        Self::new(AppDir::Temp.join("agent-chat-titles"))
    }

    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Make the thread addressable by its ID for as long as the owner is held.
    pub fn open(&self, id: AgentChatThreadId) -> Result<AgentChatThreadTitleOwner> {
        fs::create_dir_all(&self.directory).wrap_err("Creating the Agent Chat title directory")?;
        let id = id.to_string();
        let mut builder = Builder::new();
        builder.prefix(&id).rand_bytes(0);
        #[cfg(unix)]
        builder.permissions(fs::Permissions::from_mode(0o700));
        let directory = builder
            .tempdir_in(&self.directory)
            .wrap_err("Creating the live thread's title directory")?;
        File::create_new(directory.path().join(Self::UPDATE_FILE))
            .wrap_err("Creating the thread's title lock")?;
        let lease = File::create_new(directory.path().join(Self::OWNER_FILE))
            .wrap_err("Creating the thread's owner lock")?;
        lease.lock().wrap_err("Locking the live chat thread")?;
        Ok(AgentChatThreadTitleOwner::new(
            self.clone(),
            lease,
            directory,
        ))
    }

    /// Set an explicit title and replace any earlier title, including the agent's.
    pub fn rename(&self, id: AgentChatThreadId, title: &AgentChatThreadTitle) -> Result<()> {
        self.update(id, title, false)
    }

    /// Set the first permanent title. All explicit title choices take priority.
    pub fn name_automatically(
        &self,
        id: AgentChatThreadId,
        title: &AgentChatThreadTitle,
    ) -> Result<()> {
        self.update(id, title, true)
    }

    fn update(
        &self,
        id: AgentChatThreadId,
        title: &AgentChatThreadTitle,
        automatic: bool,
    ) -> Result<()> {
        let directory = self.directory.join(id.to_string());
        let _guard = Self::lock_updates(&directory)
            .wrap_err_with(|| format!("Opening chat thread {id} for a title change"))?;
        // The OS releases this lease even when a process exits without running destructors.
        let owner = Self::open_existing_lock(&directory.join(Self::OWNER_FILE))?;
        match owner.try_lock() {
            Err(TryLockError::WouldBlock) => {}
            Ok(()) => {
                bail!("chat thread {id} is no longer open");
            }
            Err(TryLockError::Error(error)) => {
                return Err(error).wrap_err("Checking chat thread liveness");
            }
        }
        if automatic && Self::read_title(&directory)?.is_some() {
            bail!("chat thread {id} already has a title");
        }
        Self::write_title(&directory, title)
    }

    fn open_existing_lock(path: &Path) -> Result<File> {
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(file) => Ok(file),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                bail!("chat thread is not open");
            }
            Err(error) => Err(error).wrap_err("Opening a live chat thread lock"),
        }
    }

    pub(super) fn lock_updates(directory: &Path) -> Result<File> {
        let file = Self::open_existing_lock(&directory.join(Self::UPDATE_FILE))?;
        file.lock()
            .wrap_err("Locking the chat title for an update")?;
        Ok(file)
    }

    pub(super) fn read_title(directory: &Path) -> Result<Option<AgentChatThreadTitle>> {
        match fs::read_to_string(directory.join(Self::TITLE_FILE)) {
            Ok(value) => Ok(Some(value.parse().wrap_err("Decoding the chat title")?)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).wrap_err("Reading the chat title"),
        }
    }

    pub(super) fn write_title(directory: &Path, title: &AgentChatThreadTitle) -> Result<()> {
        let publish = || {
            let mut temporary = NamedTempFile::new_in(directory)?;
            temporary.write_all(title.as_str().as_bytes())?;
            temporary.as_file().sync_all()?;
            temporary
                .persist(directory.join(Self::TITLE_FILE))
                .map_err(|error| error.error)?;
            eyre::Ok(())
        };
        publish().wrap_err("Saving the chat title")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_renames_respect_the_live_thread_and_keep_user_titles() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentChatThreadTitleStore::new(directory.path().to_owned());
        let cli = AgentChatThreadTitleStore::new(directory.path().to_owned());
        let id = AgentChatThreadId::new();
        let owner = store.open(id)?;
        let other_id = AgentChatThreadId::new();
        let other = store.open(other_id)?;
        let suggested = "Plan deployment".parse()?;
        let explicit = "Release notes".parse()?;
        let renamed = "Prepare release notes".parse()?;
        assert_eq!(owner.title()?, None);

        cli.name_automatically(id, &suggested)?;
        assert_eq!(owner.title()?, Some(suggested.clone()));
        assert!(cli.name_automatically(id, &renamed).is_err());
        cli.rename(id, &explicit)?;
        assert_eq!(owner.title()?, Some(explicit.clone()));
        assert!(cli.name_automatically(id, &suggested).is_err());
        owner.rename(&renamed)?;
        assert_eq!(owner.title()?, Some(renamed));
        assert_eq!(other.title()?, None);

        other.rename(&explicit)?;
        assert!(cli.name_automatically(other_id, &suggested).is_err());
        assert_eq!(other.title()?, Some(explicit));
        drop(owner);
        assert!(cli.rename(id, &suggested).is_err());
        assert!(!directory.path().join(id.to_string()).exists());
        Ok(())
    }
}
