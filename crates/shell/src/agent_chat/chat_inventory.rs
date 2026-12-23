use super::ChatSnapshot;
use super::ChatStatus;
use super::ChatStore;
use crate::AgentChatThreadId;
use eyre::Result;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

/// Presentation cache only. Never use file metadata to validate a mutation.
#[derive(Default)]
pub struct ChatInventory {
    pub rows: Vec<ChatStatus>,
    stamps: HashMap<PathBuf, (u64, SystemTime)>,
}

impl ChatStore {
    /// Retain the latest revision of each consecutive run of identical rich content.
    pub fn rich_revisions(&self, id: AgentChatThreadId, through: u64) -> Result<Vec<u64>> {
        let events = self.history(id)?;
        let mut state = ChatSnapshot::replay(
            events
                .get(..1)
                .ok_or_else(|| eyre::eyre!("Missing creation event"))?,
        )?;
        let mut steps = vec![];
        let mut previous = None;
        for event in events.iter().take_while(|e| e.revision <= through) {
            if event.revision > 1 {
                state.apply(event)?
            }
            let content =
                facet_json::to_string(&(&state.messages, &state.calls, &state.system_prompt))?;
            if previous.as_ref() == Some(&content) {
                steps.pop();
            }
            steps.push(event.revision);
            previous = Some(content);
        }
        Ok(steps)
    }
    pub fn inventory(&self, previous: Option<&ChatInventory>) -> Result<ChatInventory> {
        if !self.directory.try_exists()? {
            return Ok(ChatInventory::default());
        }
        let mut inventory = ChatInventory::default();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "ndjson")
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                && let Ok(id) = stem.parse::<AgentChatThreadId>()
            {
                let metadata = match entry.metadata() {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    result => result?,
                };
                let stamp = (metadata.len(), metadata.modified()?);
                let status = if let Some(prior) = previous
                    && prior.stamps.get(&path) == Some(&stamp)
                    && let Some(status) = prior.rows.iter().find(|row| row.chat_id == id)
                {
                    status.clone()
                } else {
                    match self.shared_snapshot(id) {
                        Err(_) if !path.try_exists()? => continue,
                        result => result?.status.clone(),
                    }
                };
                inventory.stamps.insert(path, stamp);
                inventory.rows.push(status);
            }
        }
        inventory
            .rows
            .sort_by_key(|chat| std::cmp::Reverse(chat.created_at));
        Ok(inventory)
    }
}
