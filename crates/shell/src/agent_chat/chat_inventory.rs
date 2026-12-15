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
                let metadata = entry.metadata()?;
                let stamp = (metadata.len(), metadata.modified()?);
                let status = if let Some(prior) = previous
                    && prior.stamps.get(&path) == Some(&stamp)
                    && let Some(status) = prior.rows.iter().find(|row| row.chat_id == id)
                {
                    status.clone()
                } else {
                    self.shared_snapshot(id)?.status.clone()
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
