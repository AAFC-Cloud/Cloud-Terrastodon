use super::ChatContextDraft;
use super::ChatContextReplacement;
use crate::agent_chat::ChatMessage;
use crate::agent_chat::ChatSnapshot;
use facet::Facet;
use std::collections::HashSet;

/// Comparison between a detached context draft and the active chat context.
///
/// Messages are matched by identity. A kept identity with different contents is
/// reported as a replacement, and a changed order among kept identities sets
/// `reordered`.
#[derive(Clone, Debug, Facet)]
pub struct ChatContextDiff {
    pub source_revision: u64,
    pub current_revision: u64,
    pub added: Vec<ChatMessage>,
    pub removed: Vec<ChatMessage>,
    pub replaced: Vec<ChatContextReplacement>,
    pub unchanged: Vec<ChatMessage>,
    pub reordered: bool,
}

impl ChatContextDiff {
    pub fn between(draft: &ChatContextDraft, current: &ChatSnapshot) -> Self {
        let current_by_id = current
            .messages
            .iter()
            .map(|message| (message.id, message))
            .collect::<std::collections::HashMap<_, _>>();
        let draft_by_id = draft
            .messages
            .iter()
            .map(|message| (message.id, message))
            .collect::<std::collections::HashMap<_, _>>();

        let mut added = Vec::new();
        let mut replaced = Vec::new();
        let mut unchanged = Vec::new();
        for message in &draft.messages {
            match current_by_id.get(&message.id) {
                Some(current) if current.message == message.message => {
                    unchanged.push(message.clone());
                }
                Some(current) => replaced.push(ChatContextReplacement {
                    current: (**current).clone(),
                    draft: message.clone(),
                }),
                None => added.push(message.clone()),
            }
        }
        let removed = current
            .messages
            .iter()
            .filter(|message| !draft_by_id.contains_key(&message.id))
            .cloned()
            .collect();

        let kept: HashSet<_> = current
            .messages
            .iter()
            .filter(|message| draft_by_id.contains_key(&message.id))
            .map(|message| message.id)
            .collect();
        let current_order = current
            .messages
            .iter()
            .filter(|message| kept.contains(&message.id))
            .map(|message| message.id)
            .collect::<Vec<_>>();
        let draft_order = draft
            .messages
            .iter()
            .filter(|message| kept.contains(&message.id))
            .map(|message| message.id)
            .collect::<Vec<_>>();

        Self {
            source_revision: draft.source_revision,
            current_revision: current.status.revision,
            added,
            removed,
            replaced,
            unchanged,
            reordered: current_order != draft_order,
        }
    }
}
