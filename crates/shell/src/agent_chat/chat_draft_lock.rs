use super::ChatChange;
use super::ChatDraft;
use super::ChatEdit;
use super::ChatMessageId;
use super::ChatSnapshot;
use super::ChatStore;
use crate::AgentChatThreadId;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use std::fs::File;
use std::fs::OpenOptions;

/// Scoped editor ownership. The OS releases the lock if the editor exits.
pub struct ChatDraftLock {
    store: ChatStore,
    chat: AgentChatThreadId,
    draft: ChatMessageId,
    _guard: File,
}
impl ChatStore {
    pub fn lock_draft(
        &self,
        chat: AgentChatThreadId,
        draft: ChatMessageId,
        wait: bool,
    ) -> Result<ChatDraftLock> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.path(chat).with_extension(format!("{draft}.lock")))?;
        if wait {
            file.lock()?;
        } else {
            file.try_lock()
                .map_err(|e| eyre::eyre!("Draft {draft} is locked by another editor: {e}"))?;
        }
        Ok(ChatDraftLock {
            store: self.clone(),
            chat,
            draft,
            _guard: file,
        })
    }
}
impl ChatDraftLock {
    pub fn save(
        &self,
        actor: ExecutionOrigin,
        expected_revision: u32,
        draft: ChatDraft,
    ) -> Result<ChatSnapshot> {
        ensure!(self.draft == draft.id(), "Mismatched draft lock");
        self.store.append_locked(
            self.chat,
            None,
            actor,
            ChatChange::Edit(ChatEdit::DraftUpdated {
                expected_revision,
                draft,
            }),
        )
    }
}
