use super::ChatContextCommit;
use super::ChatContextDraft;
use super::ChatContextDraftId;
use super::ChatDraft;
use super::ChatEdit;
use super::ChatFork;
use crate::agent_chat::ChatEvent;
use crate::agent_chat::ChatMessageId;
use crate::agent_chat::ChatSnapshot;
use crate::agent_chat::QueuedMessage;
use eyre::Result;
use eyre::ensure;

/// Durable draft and context metadata projected alongside the chat transcript.
#[derive(Clone, Debug, Default, facet::Facet)]
pub struct ChatEdits {
    pub drafts: Vec<ChatDraft>,
    pub context_drafts: Vec<ChatContextDraft>,
    pub cancelled: Vec<ChatMessageId>,
    pub fork: Option<ChatFork>,
    pub last_context_commit: Option<ChatContextCommit>,
}

impl ChatSnapshot {
    pub fn draft(&self, id: ChatMessageId) -> Option<&ChatDraft> {
        self.edits
            .drafts
            .iter()
            .find(|draft| draft.message.id == id)
    }

    pub fn context_draft(&self, id: ChatContextDraftId) -> Option<&ChatContextDraft> {
        self.edits
            .context_drafts
            .iter()
            .find(|draft| draft.id == id)
    }

    /// Apply one local edit to the projected snapshot.
    ///
    /// The caller owns the event sequence and revision update. This method
    /// validates the edit against the projected state, including draft
    /// revisions, exact queue permutations, and context draft ownership.
    pub fn apply_edit(&mut self, _event: &ChatEvent, edit: &ChatEdit) -> Result<()> {
        match edit {
            ChatEdit::DraftCreated(draft) => {
                ensure!(
                    self.draft(draft.message.id).is_none()
                        && !self
                            .queue
                            .iter()
                            .any(|queued| queued.message.id == draft.message.id)
                        && !self
                            .messages
                            .iter()
                            .any(|message| message.id == draft.message.id),
                    "Draft message {} already exists",
                    draft.message.id
                );
                self.edits.drafts.push(draft.clone());
            }
            ChatEdit::DraftUpdated {
                expected_revision,
                draft,
            } => {
                let existing = self
                    .edits
                    .drafts
                    .iter_mut()
                    .find(|existing| existing.message.id == draft.message.id)
                    .ok_or_else(|| eyre::eyre!("Unknown draft {}", draft.message.id))?;
                ensure!(
                    existing.revision == *expected_revision,
                    "Stale draft revision {expected_revision}, current revision is {}",
                    existing.revision
                );
                ensure!(
                    draft.revision == *expected_revision + 1,
                    "Draft revision must increase by one"
                );
                ensure!(
                    existing.created_by == draft.created_by,
                    "Draft creator cannot change"
                );
                *existing = draft.clone();
            }
            ChatEdit::DraftRemoved(message_id) => {
                let index = self
                    .edits
                    .drafts
                    .iter()
                    .position(|draft| draft.message.id == *message_id)
                    .ok_or_else(|| eyre::eyre!("Unknown draft {message_id}"))?;
                self.edits.drafts.remove(index);
            }
            ChatEdit::QueueReordered { order } => {
                ensure!(
                    order.len() == self.queue.len(),
                    "Queue order must list every queued message"
                );
                let mut remaining = self.queue.clone();
                let mut reordered = Vec::with_capacity(remaining.len());
                for id in order {
                    let index = remaining
                        .iter()
                        .position(|queued| queued.message.id == *id)
                        .ok_or_else(|| eyre::eyre!("Queue does not contain {id}"))?;
                    reordered.push(remaining.remove(index));
                }
                ensure!(remaining.is_empty(), "Queue order repeats a message");
                self.queue = reordered;
            }
            ChatEdit::QueueDequeued { message_id } => {
                let index = self
                    .queue
                    .iter()
                    .position(|queued| queued.message.id == *message_id)
                    .ok_or_else(|| eyre::eyre!("Queue does not contain {message_id}"))?;
                ensure!(
                    self.draft(*message_id).is_none(),
                    "Draft {message_id} already exists"
                );
                let queued = self.queue.remove(index);
                self.edits
                    .drafts
                    .push(ChatDraft::from_message(queued.message));
            }
            ChatEdit::QueueEnqueued {
                message_id,
                delivery,
                position,
            } => {
                let index = self
                    .edits
                    .drafts
                    .iter()
                    .position(|draft| draft.message.id == *message_id)
                    .ok_or_else(|| eyre::eyre!("Unknown draft {message_id}"))?;
                let position = (*position).unwrap_or(self.queue.len());
                ensure!(
                    position <= self.queue.len(),
                    "Queue position is out of range"
                );
                let draft = self.edits.drafts.remove(index);
                self.queue.insert(
                    position,
                    QueuedMessage {
                        delivery: *delivery,
                        message: draft.message,
                    },
                );
            }
            ChatEdit::QueueCancelled { message_id } => {
                let index = self
                    .queue
                    .iter()
                    .position(|queued| queued.message.id == *message_id)
                    .ok_or_else(|| eyre::eyre!("Queue does not contain {message_id}"))?;
                self.queue.remove(index);
                self.edits.cancelled.push(*message_id);
            }
            ChatEdit::ContextDraftCreated(draft) => {
                ensure!(
                    draft.source_chat_id == self.status.chat_id,
                    "Context draft belongs to another chat"
                );
                ensure!(
                    self.context_draft(draft.id).is_none(),
                    "Context draft {} already exists",
                    draft.id
                );
                self.edits.context_drafts.push(draft.clone());
            }
            ChatEdit::ContextDraftUpdated {
                expected_revision,
                draft,
            } => {
                let existing = self
                    .edits
                    .context_drafts
                    .iter_mut()
                    .find(|existing| existing.id == draft.id)
                    .ok_or_else(|| eyre::eyre!("Unknown context draft {}", draft.id))?;
                ensure!(
                    existing.revision == *expected_revision,
                    "Stale context draft revision {expected_revision}, current revision is {}",
                    existing.revision
                );
                ensure!(
                    draft.revision == *expected_revision + 1,
                    "Context draft revision must increase by one"
                );
                ensure!(
                    existing.created_by == draft.created_by,
                    "Draft creator cannot change"
                );
                *existing = draft.clone();
            }
            ChatEdit::ContextDraftRemoved(draft_id) => {
                let index = self
                    .edits
                    .context_drafts
                    .iter()
                    .position(|draft| draft.id == *draft_id)
                    .ok_or_else(|| eyre::eyre!("Unknown context draft {draft_id}"))?;
                self.edits.context_drafts.remove(index);
            }
            ChatEdit::ContextCommitted(commit) => {
                ensure!(
                    self.context_draft(commit.draft_id).is_some(),
                    "Unknown context draft {}",
                    commit.draft_id
                );
                self.edits.last_context_commit = Some(commit.clone());
            }
            ChatEdit::ForkCreated(fork) => {
                ensure!(
                    self.edits.fork.is_none(),
                    "Chat already has a fork backlink"
                );
                ensure!(
                    fork.parent_chat_id != self.status.chat_id,
                    "A chat cannot fork itself"
                );
                self.edits.fork = Some(fork.clone());
            }
        }
        self.status.pending = self.queue.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentChatThreadId;
    use crate::agent_chat::ChatChange;
    use crate::agent_chat::ChatContextDraft;
    use crate::agent_chat::ChatContextDraftId;
    use crate::agent_chat::ChatDelivery;
    use crate::agent_chat::ChatDraft;
    use crate::agent_chat::ChatEdit;
    use crate::agent_chat::ChatEvent;
    use crate::agent_chat::ChatFork;
    use crate::agent_chat::ChatMessage;
    use crate::agent_chat::ChatSnapshot;
    use crate::agent_chat::QueuedMessage;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_ollama_types::OllamaMessage;
    use cloud_terrastodon_ollama_types::OllamaMessageRole;
    use jiff::Timestamp;

    fn created_event(chat_id: AgentChatThreadId) -> ChatEvent {
        ChatEvent {
            schema_version: ChatEvent::VERSION,
            context_commit_superseded: false,
            closing_reply: None,
            caller: None,
            chat_id,
            revision: 1,
            timestamp: Timestamp::now(),
            actor: ExecutionOrigin::User,
            change: ChatChange::Created {
                profile: Default::default(),
                model: "local".parse().unwrap(),
                title: "Chat".into(),
                system_prompt: String::new(),
            },
        }
    }

    fn edit_event(chat_id: AgentChatThreadId, revision: u64) -> ChatEvent {
        ChatEvent {
            schema_version: ChatEvent::VERSION,
            context_commit_superseded: false,
            closing_reply: None,
            caller: None,
            chat_id,
            revision,
            timestamp: Timestamp::now(),
            actor: ExecutionOrigin::User,
            change: ChatChange::Paused,
        }
    }

    fn snapshot() -> ChatSnapshot {
        ChatSnapshot::replay(&[created_event(AgentChatThreadId::new())]).unwrap()
    }

    fn queued(role: OllamaMessageRole, text: &str) -> QueuedMessage {
        QueuedMessage {
            delivery: ChatDelivery::Queue,
            message: ChatMessage::new(ExecutionOrigin::User, OllamaMessage::new(role, text)),
        }
    }

    #[test]
    fn draft_updates_require_the_revision_the_editor_read() {
        let mut chat = snapshot();
        let event = edit_event(chat.status.chat_id, 2);
        let draft = ChatDraft::new(
            CallerPrincipal::Human,
            OllamaMessage::new(OllamaMessageRole::User, "first"),
        );
        chat.apply_edit(&event, &ChatEdit::DraftCreated(draft.clone()))
            .unwrap();

        let revised = draft.revised(
            CallerPrincipal::AnonymousAgent,
            OllamaMessage::new(OllamaMessageRole::User, "second"),
        );
        assert_eq!(revised.created_by, Some(CallerPrincipal::Human));
        assert_eq!(
            revised.last_edited_by,
            Some(CallerPrincipal::AnonymousAgent)
        );
        assert!(
            chat.apply_edit(
                &event,
                &ChatEdit::DraftUpdated {
                    expected_revision: 99,
                    draft: revised.clone(),
                },
            )
            .is_err()
        );
        chat.apply_edit(
            &event,
            &ChatEdit::DraftUpdated {
                expected_revision: draft.revision,
                draft: revised,
            },
        )
        .unwrap();
        assert_eq!(chat.draft(draft.id()).unwrap().revision, 2);
    }

    #[test]
    fn queue_reorder_requires_an_exact_permutation() {
        let chat_id = AgentChatThreadId::new();
        let mut events = vec![created_event(chat_id)];
        for (index, text) in ["a", "b", "c"].into_iter().enumerate() {
            events.push(ChatEvent {
                schema_version: ChatEvent::VERSION,
                context_commit_superseded: false,
                closing_reply: None,
                caller: None,
                chat_id,
                revision: index as u64 + 2,
                timestamp: Timestamp::now(),
                actor: ExecutionOrigin::User,
                change: ChatChange::Enqueued(queued(OllamaMessageRole::User, text)),
            });
        }
        let mut chat = ChatSnapshot::replay(&events).unwrap();
        let event = edit_event(chat_id, 5);
        let ids = chat
            .queue
            .iter()
            .map(|queued| queued.message.id)
            .collect::<Vec<_>>();
        assert!(
            chat.apply_edit(
                &event,
                &ChatEdit::QueueReordered {
                    order: vec![ids[0], ids[0], ids[2]],
                },
            )
            .is_err()
        );
        chat.apply_edit(
            &event,
            &ChatEdit::QueueReordered {
                order: vec![ids[2], ids[0], ids[1]],
            },
        )
        .unwrap();
        assert_eq!(
            chat.queue
                .iter()
                .map(|queued| queued.message.id)
                .collect::<Vec<_>>(),
            vec![ids[2], ids[0], ids[1]]
        );
    }

    #[test]
    fn dequeued_messages_become_drafts_and_can_be_enqueued_in_order() {
        let chat_id = AgentChatThreadId::new();
        let mut events = vec![created_event(chat_id)];
        for (index, text) in ["a", "b"].into_iter().enumerate() {
            events.push(ChatEvent {
                schema_version: ChatEvent::VERSION,
                context_commit_superseded: false,
                closing_reply: None,
                caller: None,
                chat_id,
                revision: index as u64 + 2,
                timestamp: Timestamp::now(),
                actor: ExecutionOrigin::User,
                change: ChatChange::Enqueued(queued(OllamaMessageRole::User, text)),
            });
        }
        let mut chat = ChatSnapshot::replay(&events).unwrap();
        let event = edit_event(chat_id, 4);
        let first = chat.queue[0].message.id;
        chat.apply_edit(&event, &ChatEdit::QueueDequeued { message_id: first })
            .unwrap();
        assert_eq!(chat.queue.len(), 1);
        assert_eq!(chat.draft(first).unwrap().revision, 1);

        chat.apply_edit(
            &event,
            &ChatEdit::QueueEnqueued {
                message_id: first,
                delivery: ChatDelivery::Steer,
                position: Some(0),
            },
        )
        .unwrap();
        assert_eq!(chat.queue[0].message.id, first);
        assert_eq!(chat.queue[0].delivery, ChatDelivery::Steer);
        assert!(chat.draft(first).is_none());
    }

    #[test]
    fn context_drafts_are_owned_by_their_source_chat() {
        let mut chat = snapshot();
        let event = edit_event(chat.status.chat_id, 2);
        let draft = ChatContextDraft::new(CallerPrincipal::Human, &chat);
        chat.apply_edit(&event, &ChatEdit::ContextDraftCreated(draft.clone()))
            .unwrap();
        assert_eq!(chat.context_draft(draft.id).unwrap().source_revision, 1);

        let revised = draft.revised(CallerPrincipal::AnonymousAgent, Vec::new());
        assert_eq!(revised.created_by, Some(CallerPrincipal::Human));
        assert_eq!(
            revised.last_edited_by,
            Some(CallerPrincipal::AnonymousAgent)
        );
        assert_eq!(revised.author, draft.author);
        let mut foreign = draft.clone();
        foreign.id = ChatContextDraftId::default();
        foreign.source_chat_id = AgentChatThreadId::new();
        assert!(
            chat.apply_edit(&event, &ChatEdit::ContextDraftCreated(foreign))
                .is_err()
        );
    }

    #[test]
    fn context_commit_metadata_requires_a_known_draft() {
        let mut chat = snapshot();
        let event = edit_event(chat.status.chat_id, 2);
        let draft = ChatContextDraft::new(CallerPrincipal::Human, &chat);
        let commit = ChatContextCommit {
            draft_id: draft.id,
            source_revision: draft.source_revision,
            committed_at: Timestamp::now(),
            deferred: false,
        };
        assert!(
            chat.apply_edit(&event, &ChatEdit::ContextCommitted(commit.clone()))
                .is_err()
        );
        chat.apply_edit(&event, &ChatEdit::ContextDraftCreated(draft))
            .unwrap();
        chat.apply_edit(&event, &ChatEdit::ContextCommitted(commit))
            .unwrap();
        assert!(chat.edits.last_context_commit.is_some());
    }

    #[test]
    fn a_fork_backlink_is_recorded_once_and_cannot_point_at_itself() {
        let mut chat = snapshot();
        let event = edit_event(chat.status.chat_id, 2);
        let fork = ChatFork {
            parent_chat_id: AgentChatThreadId::new(),
            source_revision: 7,
            created_at: Timestamp::now(),
        };
        chat.apply_edit(&event, &ChatEdit::ForkCreated(fork.clone()))
            .unwrap();
        assert_eq!(chat.edits.fork.as_ref(), Some(&fork));
        assert!(
            chat.apply_edit(&event, &ChatEdit::ForkCreated(fork))
                .is_err()
        );

        let mut selfish = snapshot();
        let fork = ChatFork {
            parent_chat_id: selfish.status.chat_id,
            source_revision: 1,
            created_at: Timestamp::now(),
        };
        assert!(
            selfish
                .apply_edit(&event, &ChatEdit::ForkCreated(fork))
                .is_err()
        );
    }
}
