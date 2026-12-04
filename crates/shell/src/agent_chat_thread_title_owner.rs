use crate::AgentChatThreadTitle;
use crate::AgentChatThreadTitleStore;
use eyre::Result;
use std::fs::File;
use tempfile::TempDir;

/// Keeps one thread's title available to CLI processes while the window owns it.
#[derive(Debug)]
pub struct AgentChatThreadTitleOwner {
    store: AgentChatThreadTitleStore,
    // Release the liveness lock before removing the session directory.
    _lease: File,
    directory: TempDir,
}

impl AgentChatThreadTitleOwner {
    pub(super) fn new(store: AgentChatThreadTitleStore, lease: File, directory: TempDir) -> Self {
        Self {
            store,
            _lease: lease,
            directory,
        }
    }

    pub fn store(&self) -> &AgentChatThreadTitleStore {
        &self.store
    }

    /// The chosen title, if a user or the agent has supplied one yet.
    pub fn title(&self) -> Result<Option<AgentChatThreadTitle>> {
        AgentChatThreadTitleStore::read_title(self.directory.path())
    }

    /// Rename this thread explicitly from its owning window.
    pub fn rename(&self, title: &AgentChatThreadTitle) -> Result<()> {
        let _guard = AgentChatThreadTitleStore::lock_updates(self.directory.path())?;
        AgentChatThreadTitleStore::write_title(self.directory.path(), title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentChatThreadId;

    #[test]
    fn ownership_is_required_even_when_a_crashed_thread_left_its_title() -> Result<()> {
        let root = tempfile::tempdir()?;
        let store = AgentChatThreadTitleStore::new(root.path().to_owned());
        let id = AgentChatThreadId::new();
        let owner = store.open(id)?;
        let title = "Draft release".parse()?;
        owner.rename(&title)?;

        let AgentChatThreadTitleOwner {
            _lease, directory, ..
        } = owner;
        drop(_lease);
        assert!(directory.path().is_dir());
        assert!(store.rename(id, &title).is_err());
        Ok(())
    }
}
