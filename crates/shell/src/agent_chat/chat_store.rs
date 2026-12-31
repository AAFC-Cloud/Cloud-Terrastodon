use super::ChatChange;
use super::ChatEvent;
use super::ChatSnapshot;
use super::ChatStatus;
use crate::AgentChatThreadId;
use crate::CommandProfileId;
use crate::ShellToolResults;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaModelName;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use jiff::Timestamp;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::{self};
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::SystemTime;

#[cfg(test)]
thread_local! {
    static PROJECTION_READS: std::cell::RefCell<Vec<(u64, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

// Use the existing projection cache's retention window for idle sessions too.
// A driver or viewer holding a session always keeps its live workspace.
const RECENT_CHATS: usize = 16;

type Stamp = (u64, SystemTime, Option<SystemTime>, (u64, u64));
type Entry = (PathBuf, Stamp, u64, Arc<ChatSnapshot>);
static RECENT: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static SESSIONS: Mutex<Vec<(PathBuf, ShellToolResults)>> = Mutex::new(Vec::new());

/// A newline commits one event. The writer locks only for the compare-and-append.
/// Readers ignore an unterminated tail, including a partial UTF-8 code point.
#[derive(Debug, Clone)]
pub struct ChatStore {
    pub(super) directory: PathBuf,
}

impl ChatStore {
    /// Identity of this chat inventory for caches shared across workspaces.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn session(&self, id: AgentChatThreadId) -> Result<ShellToolResults> {
        let path = self.path(id);
        let mut sessions = SESSIONS
            .lock()
            .map_err(|error| eyre::eyre!("Locking chat sessions: {error}"))?;
        let session = sessions
            .iter()
            .position(|(key, _)| key == &path)
            .map(|index| sessions.remove(index).1)
            .unwrap_or_default();
        sessions.insert(0, (path, session.clone()));
        let mut recent = 0;
        sessions.retain(|(_, session)| {
            recent += 1;
            recent <= RECENT_CHATS || Arc::strong_count(&session.variables) > 1
        });
        Ok(session)
    }
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }
    pub(super) fn path(&self, id: AgentChatThreadId) -> PathBuf {
        self.directory.join(format!("{id}.ndjson"))
    }

    pub fn claim(&self, id: AgentChatThreadId) -> Result<File> {
        self.try_claim(id)?
            .ok_or_else(|| eyre::eyre!("Another client owns {id}"))
    }

    pub(super) fn try_claim(&self, id: AgentChatThreadId) -> Result<Option<File>> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.directory.join(format!("{id}.owner")))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
    pub fn create(
        &self,
        model: OllamaModelName,
        title: String,
        system_prompt: String,
        actor: ExecutionOrigin,
    ) -> Result<ChatStatus> {
        self.create_with_profile(
            model,
            title,
            system_prompt,
            actor,
            CommandProfileId::default(),
        )
    }

    /// Start a chat with the profile selected by the user or inherited from
    /// its source conversation. The first event records this choice for replay.
    pub fn create_with_profile(
        &self,
        model: OllamaModelName,
        title: String,
        system_prompt: String,
        actor: ExecutionOrigin,
        profile: CommandProfileId,
    ) -> Result<ChatStatus> {
        ensure!(!title.trim().is_empty(), "Chat title cannot be blank");
        fs::create_dir_all(&self.directory)?;
        let id = AgentChatThreadId::new();
        let event = ChatEvent {
            schema_version: ChatEvent::VERSION,
            context_commit_superseded: false,
            closing_reply: None,
            chat_id: id,
            revision: 1,
            caller: ChatEvent::caller(),
            timestamp: Timestamp::now(),
            actor,
            change: ChatChange::Created {
                profile,
                model,
                title,
                system_prompt,
            },
        };
        let mut file = tempfile::NamedTempFile::new_in(&self.directory)?;
        Self::write(file.as_file_mut(), &event)?;
        file.persist_noclobber(self.path(id)).map_err(|e| e.error)?;
        Ok(ChatSnapshot::replay(&[event])?.status)
    }
    fn write(file: &mut File, event: &ChatEvent) -> Result<()> {
        let mut line = facet_json::to_string(event)?;
        line.push('\n');
        file.write_all(line.as_bytes())?;
        file.sync_data()?;
        Ok(())
    }
    fn read(file: impl Read, id: AgentChatThreadId, start: u64) -> Result<(Vec<ChatEvent>, u64)> {
        let mut events = Vec::new();
        let mut reader = BufReader::new(file);
        let mut line = vec![];
        let mut committed = 0;
        loop {
            line.clear();
            let len = reader.read_until(b'\n', &mut line)?;
            if line.last() != Some(&b'\n') {
                break;
            }
            let event: ChatEvent = facet_json::from_str(std::str::from_utf8(&line)?.trim_end())
                .wrap_err_with(|| {
                    format!("Reading {id} event {}", start + events.len() as u64 + 1)
                })?;
            ensure!(
                event.supported_schema(),
                "Unsupported chat schema {} for {id}",
                event.schema_version
            );
            ensure!(
                event.chat_id == id && event.revision == start + events.len() as u64 + 1,
                "Corrupt event sequence for {id}"
            );
            events.push(event);
            committed += len as u64;
        }
        ensure!(
            start > 0 || !events.is_empty(),
            "Chat {id} is missing its creation event"
        );
        Ok((events, committed))
    }
    pub async fn watch(
        &self,
        id: AgentChatThreadId,
        after: u64,
        executor: &cloud_terrastodon_execution::CloudTerrastodonExecutor,
    ) -> Result<Vec<ChatEvent>> {
        let mut seen = None;
        loop {
            executor.cancellation().bail_if_cancelled()?;
            let size = std::fs::metadata(self.path(id))?.len();
            if seen != Some(size) {
                let events = self.history(id)?;
                ensure!(
                    after <= events.len() as u64,
                    "Unknown chat revision {after}"
                );
                if events.len() as u64 > after {
                    return Ok(events.into_iter().skip(after as usize).collect());
                }
                seen = Some(size);
            }
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
    }
    pub fn history(&self, id: AgentChatThreadId) -> Result<Vec<ChatEvent>> {
        let file = File::open(self.path(id)).wrap_err_with(|| format!("Opening {id}"))?;
        file.lock_shared()?;
        Ok(Self::read(&file, id, 0)?.0)
    }
    pub fn snapshot(&self, id: AgentChatThreadId) -> Result<ChatSnapshot> {
        Ok(self.shared_snapshot(id)?.as_ref().clone())
    }
    pub fn exists(&self, id: AgentChatThreadId) -> bool {
        self.path(id).is_file()
    }
    pub fn shared_snapshot(&self, id: AgentChatThreadId) -> Result<Arc<ChatSnapshot>> {
        let file = File::open(self.path(id)).wrap_err_with(|| format!("Opening {id}"))?;
        file.lock_shared()?;
        Ok(self.project(&file, id)?.0)
    }

    // Writers hold the journal lock. Only newline-terminated bytes advance the
    // cursor, so a torn final event is reread after repair or completion.
    fn project(&self, mut file: &File, id: AgentChatThreadId) -> Result<(Arc<ChatSnapshot>, u64)> {
        let path = self.path(id);
        let metadata = file.metadata()?;
        #[cfg(unix)]
        let identity = {
            use std::os::unix::fs::MetadataExt;
            (metadata.dev(), metadata.ino())
        };
        #[cfg(windows)]
        let identity = {
            // NTFS can preserve creation time across delete/recreate.
            let info = winapi_util::file::information(file)?;
            (info.volume_serial_number(), info.file_index())
        };
        #[cfg(not(any(unix, windows)))]
        let identity = (0, 0);
        let stamp = (
            metadata.len(),
            metadata.modified()?,
            metadata.created().ok(),
            identity,
        );
        let cached = RECENT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|entry| entry.0 == path)
            .cloned();
        let (snapshot, offset) = if let Some((_, old, offset, previous)) = cached
            && old.2 == stamp.2
            && old.3 == stamp.3
            && (old == stamp || old.0 < stamp.0)
        {
            if old == stamp {
                return Ok((previous, offset));
            }
            file.seek(SeekFrom::Start(offset))?;
            #[cfg(test)]
            PROJECTION_READS.with_borrow_mut(|v| v.push((offset, stamp.0 - offset)));
            let (events, len) = Self::read(file, id, previous.status.revision)?;
            let mut next = previous;
            for event in &events {
                Arc::make_mut(&mut next).apply(event)?;
            }
            (next, offset + len)
        } else {
            #[cfg(test)]
            PROJECTION_READS.with_borrow_mut(|v| v.push((0, stamp.0)));
            let (events, len) = Self::read(file, id, 0)?;
            (Arc::new(ChatSnapshot::replay(&events)?), len)
        };
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        recent.retain(|entry| entry.0 != path);
        recent.truncate(RECENT_CHATS - 1);
        recent.insert(0, (path, stamp, offset, snapshot.clone()));
        Ok((snapshot, offset))
    }
    pub fn at(&self, id: AgentChatThreadId, revision: Option<u64>) -> Result<ChatSnapshot> {
        let events = self.history(id)?;
        let end = revision
            .map(usize::try_from)
            .transpose()?
            .unwrap_or(events.len());
        ChatSnapshot::replay(
            events
                .get(..end)
                .ok_or_else(|| eyre::eyre!("Unknown revision {end}"))?,
        )
    }
    pub fn list(&self) -> Result<Vec<ChatStatus>> {
        Ok(self.inventory(None)?.rows)
    }
    /// Remove exactly the reviewed chat journal, excluding concurrent drivers,
    /// message edits and unsaved drafts. Forks have independent journals.
    pub fn delete(&self, id: AgentChatThreadId, expected: u64) -> Result<()> {
        let _owner = self.claim(id)?;
        let path = self.path(id);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .wrap_err_with(|| format!("opening chat {id} for deletion"))?;
        file.try_lock()
            .wrap_err_with(|| format!("Chat {id} is busy. Retry when the current edit finishes"))?;
        let (chat, _) = self.project(&file, id)?;
        ensure!(
            chat.status.revision == expected,
            "Chat {id} changed since revision {expected}. Refresh and review it before deleting"
        );
        let _editors = chat
            .edits
            .drafts
            .iter()
            .map(|draft| self.lock_draft(id, draft.id(), false))
            .collect::<Result<Vec<_>>>()?;
        fs::remove_file(&path).wrap_err_with(|| format!("permanently deleting chat {id}"))?;
        RECENT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|entry| entry.0 != path);
        SESSIONS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|entry| entry.0 != path);
        Ok(())
    }

    pub fn append(
        &self,
        id: AgentChatThreadId,
        expected: Option<u64>,
        actor: ExecutionOrigin,
        change: ChatChange,
    ) -> Result<ChatSnapshot> {
        use super::ChatEdit;
        let _editor = match &change {
            ChatChange::Edit(ChatEdit::DraftUpdated { draft, .. }) => {
                Some(self.lock_draft(id, draft.id(), false)?)
            }
            ChatChange::Edit(
                ChatEdit::DraftRemoved(mid)
                | ChatEdit::QueueEnqueued {
                    message_id: mid, ..
                },
            ) => Some(self.lock_draft(id, *mid, false)?),
            _ => None,
        };
        self.append_locked(id, expected, actor, change)
    }
    pub(super) fn append_locked(
        &self,
        id: AgentChatThreadId,
        expected: Option<u64>,
        actor: ExecutionOrigin,
        change: ChatChange,
    ) -> Result<ChatSnapshot> {
        self.append_checked(id, expected, actor, change, || Ok(()))
    }

    /// Serialize the decision with competing CLI and GUI reviewers. Never grant a
    /// rule for a stale call, or release a waiting driver before saving the grant.
    pub fn submit_review(
        &self,
        id: AgentChatThreadId,
        call: super::ChatCallId,
        revision: u64,
        choice: super::ChatReviewChoice,
        save_grants: impl FnOnce() -> Result<()>,
    ) -> Result<ChatSnapshot> {
        self.submit_review_as(
            id,
            call,
            revision,
            choice,
            &cloud_terrastodon_execution::CallerPrincipal::Human,
            save_grants,
        )
    }
    pub(crate) fn submit_review_as(
        &self,
        id: AgentChatThreadId,
        call: super::ChatCallId,
        revision: u64,
        choice: super::ChatReviewChoice,
        reviewer: &cloud_terrastodon_execution::CallerPrincipal,
        save_grants: impl FnOnce() -> Result<()>,
    ) -> Result<ChatSnapshot> {
        self.append_checked(
            id,
            None,
            reviewer.origin(),
            ChatChange::Progress(super::ChatProgress::Review {
                call,
                revision,
                choice,
                reviewer: Some(reviewer.clone()),
            }),
            save_grants,
        )
    }

    fn append_checked(
        &self,
        id: AgentChatThreadId,
        expected: Option<u64>,
        actor: ExecutionOrigin,
        change: ChatChange,
        before_publish: impl FnOnce() -> Result<()>,
    ) -> Result<ChatSnapshot> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(self.path(id))
            .wrap_err_with(|| format!("Opening {id}"))?;
        file.lock()?;
        let (current, offset) = self.project(&file, id)?;
        let mut chat = current.as_ref().clone();
        if matches!(change, ChatChange::Progress(super::ChatProgress::Cancelled))
            && chat.status.state.terminal()
            && expected.is_none()
        {
            return Ok(chat);
        }
        let revision = chat.status.revision;
        if let Some(expected) = expected {
            ensure!(
                expected == revision,
                "Stale {id} revision {expected}, current revision is {revision}"
            );
        }
        // Older callers may still submit full bodies. Compact them only when the
        // historical projection can reproduce the exact message sequence.
        let change = match change {
            ChatChange::Progress(super::ChatProgress::Requested(body)) => {
                let messages = body.messages.as_slice();
                let history = match messages.split_first() {
                    Some((first, rest))
                        if rest.len() == chat.messages.len()
                            && first
                                == &OllamaMessage::new(
                                    OllamaMessageRole::System,
                                    chat.model_system_prompt(),
                                ) =>
                    {
                        rest
                    }
                    _ => messages,
                };
                if history.iter().eq(chat.messages.iter().map(|m| &m.message)) {
                    ChatChange::Progress(super::ChatProgress::request_metadata(&body))
                } else {
                    ChatChange::Progress(super::ChatProgress::Requested(body))
                }
            }
            other => other,
        };
        use super::ChatDelivery;
        use super::ChatEdit;
        use super::ChatMessage;
        use super::ChatProgress;
        use super::ChatState;
        use cloud_terrastodon_ollama_types::OllamaMessage;
        use cloud_terrastodon_ollama_types::OllamaMessageRole;
        let caller = ChatEvent::caller();
        if matches!(
            change,
            ChatChange::Commit { .. } | ChatChange::ReplaceContext(_)
        ) && let ChatState::Executing(active) = chat.status.state
        {
            ensure!(
                caller
                    .as_ref()
                    .is_some_and(|scope| scope.thread_id.as_deref()
                        == Some(id.to_string().as_str())
                        && scope.tool_call_id.as_deref() == Some(active.to_string().as_str())),
                "Only the executing tool may defer a context replacement"
            );
        }
        let context_commit_superseded = chat.replacement.is_some()
            && matches!(
                &change,
                ChatChange::Enqueued(super::QueuedMessage {
                    delivery: ChatDelivery::Steer,
                    ..
                }) | ChatChange::Edit(ChatEdit::QueueEnqueued {
                    delivery: ChatDelivery::Steer,
                    ..
                })
            );
        let closing_reply = (matches!(
            &change,
            ChatChange::Progress(
                ChatProgress::Cancelled
                    | ChatProgress::Interrupted
                    | ChatProgress::Failed(_)
                    | ChatProgress::Review {
                        choice: super::ChatReviewChoice::Deny { stop: true, .. },
                        ..
                    }
            )
        ) && chat
            .messages
            .last()
            .is_some_and(|m| m.message.role == OllamaMessageRole::Tool))
        .then(|| {
            ChatMessage::new(
                ExecutionOrigin::Agent,
                OllamaMessage::new(
                    OllamaMessageRole::Assistant,
                    "Stopped before finishing the reply.",
                ),
            )
        });
        let event = ChatEvent {
            schema_version: ChatEvent::VERSION,
            context_commit_superseded,
            closing_reply,
            chat_id: id,
            revision: revision + 1,
            caller,
            timestamp: Timestamp::now(),
            actor,
            change,
        };
        chat.apply(&event)?;
        before_publish()?;
        file.seek(SeekFrom::Start(offset))?;
        file.set_len(offset)?;
        Self::write(&mut file, &event)?;
        Ok(chat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_chat::ChatDelivery;
    use crate::agent_chat::ChatMessage;
    use crate::agent_chat::QueuedMessage;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_ollama_types::OllamaMessage;
    use cloud_terrastodon_ollama_types::OllamaMessageRole;

    #[test]
    fn projection_skips_idle_reads_and_seeks_to_the_committed_tail() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().to_owned());
        let user = ExecutionOrigin::User;
        let id = store
            .create("local".parse()?, "Tail".into(), String::new(), user)?
            .chat_id;
        let path = store.path(id);
        let initial = path.metadata()?.len();
        let first = store.shared_snapshot(id)?;
        PROJECTION_READS.with_borrow_mut(Vec::clear);
        for _ in 0..5 {
            assert!(Arc::ptr_eq(&first, &store.shared_snapshot(id)?));
        }
        let mut event = store.history(id)?.remove(0);
        event.change = ChatChange::Paused;
        event.revision = 2;
        ChatStore::write(&mut OpenOptions::new().append(true).open(&path)?, &event)?;
        assert!(store.shared_snapshot(id)?.status.paused);
        let len = path.metadata()?.len();
        PROJECTION_READS.with_borrow(|v| assert_eq!(v, &[(initial, len - initial)]));
        Ok(())
    }

    #[test]
    fn legacy_request_export_preserves_the_recorded_body() -> Result<()> {
        use crate::agent_chat::ChatProgress;
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().to_owned());
        let user = ExecutionOrigin::User;
        let id = store
            .create("local".parse()?, "Legacy".into(), "System".into(), user)?
            .chat_id;
        let message = ChatMessage::new(
            user,
            OllamaMessage::new(OllamaMessageRole::User, "question"),
        );
        let mid = message.id;
        store.append(
            id,
            None,
            user,
            ChatChange::Enqueued(QueuedMessage {
                message,
                delivery: ChatDelivery::Queue,
            }),
        )?;
        let chat = store.append(id, None, user, ChatChange::Delivered(mid))?;
        let mut body = ChatStore::request_body(
            &chat,
            "old-model".parse()?,
            &crate::AgentApprovalPolicy::default(),
        )?;
        body.messages[0].content = "Historical system text".into();
        // Write the original wire format directly to exercise legacy replay.
        let event = ChatEvent {
            schema_version: ChatEvent::VERSION,
            context_commit_superseded: false,
            closing_reply: None,
            chat_id: id,
            revision: 4,
            caller: None,
            timestamp: Timestamp::now(),
            actor: ExecutionOrigin::Agent,
            change: ChatChange::Progress(ChatProgress::Requested(body.clone())),
        };
        ChatStore::write(
            &mut OpenOptions::new().append(true).open(store.path(id))?,
            &event,
        )?;
        assert_eq!(store.shared_snapshot(id)?.request_revision, Some(4));
        assert_eq!(
            store.request_json(id, 4, true)?,
            facet_json::to_string_pretty(&body)?
        );
        Ok(())
    }

    #[test]
    fn image_turns_record_one_payload_and_reconstruct_request_json() -> Result<()> {
        use crate::agent_chat::ChatProgress;
        use cloud_terrastodon_ollama_types::OllamaImage;
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().to_owned());
        let user = ExecutionOrigin::User;
        let agent = ExecutionOrigin::Agent;
        let id = store
            .create("local".parse()?, "Image".into(), "System".into(), user)?
            .chat_id;
        let mut sizes = vec![];
        let mut legacy = 0;
        let mut compact = 0;
        for _ in 0..8 {
            let mut input = OllamaMessage::new(OllamaMessageRole::User, "image");
            input.images.push(OllamaImage::from_bytes(&[1; 8192])?);
            let message = ChatMessage::new(user, input);
            let mid = message.id;
            store.append(
                id,
                None,
                user,
                ChatChange::Enqueued(QueuedMessage {
                    message,
                    delivery: ChatDelivery::Queue,
                }),
            )?;
            let chat = store.append(id, None, user, ChatChange::Delivered(mid))?;
            let body = ChatStore::request_body(
                &chat,
                "local".parse()?,
                &crate::AgentApprovalPolicy::default(),
            )?;
            let summary = ChatProgress::request_metadata(&body);
            legacy += facet_json::to_string(&ChatProgress::Requested(body.clone()))?.len();
            compact += facet_json::to_string(&summary)?.len();
            let request = if sizes.is_empty() {
                ChatProgress::Requested(body.clone())
            } else {
                summary
            };
            let next = store.append(id, None, agent, ChatChange::Progress(request))?;
            assert!(
                matches!(store.history(id)?.last().map(|event|&event.change), Some(ChatChange::Progress(ChatProgress::RequestMetadata{settings,..})) if settings.messages.is_empty())
            );
            assert_eq!(
                store.request_json(id, next.status.revision, true)?,
                facet_json::to_string_pretty(&body)?
            );
            store.append(
                id,
                None,
                agent,
                ChatChange::Progress(ChatProgress::Generated {
                    assistant: ChatMessage::new(
                        agent,
                        OllamaMessage::new(OllamaMessageRole::Assistant, "ack"),
                    ),
                    ids: vec![],
                    measurement: None,
                }),
            )?;
            sizes.push(store.path(id).metadata()?.len());
        }
        eprintln!(
            "8 image turns: request payloads {legacy} -> {compact} bytes, journal sizes {sizes:?}"
        );
        assert!(compact * 10 < legacy);
        assert!(sizes[7] <= sizes[3] * 2 + 128);
        Ok(())
    }

    #[test]
    fn pending_message_survives_reopen_racing_delivery_and_torn_tail() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().to_owned());
        let user = ExecutionOrigin::User;
        let id = store
            .create("local".parse()?, "Chat".into(), String::new(), user)?
            .chat_id;
        let message = ChatMessage::new(user, OllamaMessage::new(OllamaMessageRole::User, "hello"));
        let mid = message.id;
        store.append(
            id,
            Some(1),
            user,
            ChatChange::Enqueued(QueuedMessage {
                delivery: ChatDelivery::Queue,
                message,
            }),
        )?;
        let reopened = ChatStore::new(dir.path().to_owned());
        assert_eq!(reopened.list()?[0].pending, 1);
        assert_eq!(reopened.snapshot(id)?.queue[0].message.id, mid);
        OpenOptions::new()
            .append(true)
            .open(store.path(id))?
            .write_all(&[b'{', 0xf0])?;
        let results = std::thread::scope(|s| {
            let writers = [&store, &reopened].map(|writer| {
                s.spawn(move || writer.append(id, Some(2), user, ChatChange::Delivered(mid)))
            });
            writers.map(|w| w.join().unwrap())
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        let snapshot = reopened.snapshot(id)?;
        assert_eq!(snapshot.messages.len(), 1);
        assert!(snapshot.queue.is_empty());
        assert_eq!(snapshot.status.revision, 3);
        let mut invalid = store.history(id)?.remove(0);
        invalid.schema_version += 1;
        let mut file = File::create(store.path(id))?;
        ChatStore::write(&mut file, &invalid)?;
        let before = fs::read(store.path(id))?;
        assert!(store.append(id, None, user, ChatChange::Paused).is_err());
        assert_eq!(fs::read(store.path(id))?, before);
        Ok(())
    }

    #[test]
    fn deletion_checks_the_reviewed_chat_and_excludes_active_drivers() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = ChatStore::new(tmp.path().into());
        let actor = ExecutionOrigin::User;
        let create = || store.create("local".parse()?, "Same title".into(), String::new(), actor);
        let old = create()?;
        let keep = create()?;
        let id = old.chat_id;
        // An old visibility marker does not hide a journal or delete any data.
        fs::write(store.path(id).with_extension("archived"), b"")?;
        let before = store.inventory(None)?;
        assert_eq!(before.rows.len(), 2);
        let current = store.append(id, None, actor, ChatChange::Paused)?.status;
        assert!(store.delete(id, old.revision).is_err());
        let driver = store.claim(id)?;
        assert!(store.delete(id, current.revision).is_err());
        assert!(store.snapshot(id)?.status.paused);
        drop(driver);
        let session = store.session(id)?;
        store.delete(id, current.revision)?;
        assert!(!Arc::ptr_eq(
            &session.variables,
            &store.session(id)?.variables
        ));
        assert!(store.snapshot(id).is_err());
        assert!(store.append(id, None, actor, ChatChange::Resumed).is_err());
        let after = store.inventory(Some(&before))?;
        assert_eq!(after.rows.len(), 1);
        assert_eq!(after.rows[0].chat_id, keep.chat_id);
        Ok(())
    }

    #[test]
    fn inventory_refresh_uses_creation_time_and_replay_checks_changed_prefixes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let store = ChatStore::new(tmp.path().into());
        let created = store.create(
            "local".parse()?,
            "before".into(),
            String::new(),
            ExecutionOrigin::User,
        )?;
        let id = created.chat_id;
        let old = store.inventory(None)?;
        store.append(id, None, ExecutionOrigin::User, ChatChange::Paused)?;
        let current = store.inventory(Some(&old))?;
        assert_eq!(current.rows[0].created_at, created.created_at);
        assert_eq!(old.rows[0].updated_at, created.created_at);
        assert_eq!(
            current.rows[0].updated_at,
            store.history(id)?.last().unwrap().timestamp
        );
        assert!(current.rows[0].paused && !old.rows[0].paused);
        let path = store.path(id);
        let text = fs::read_to_string(&path)?;
        fs::write(path, text.replace("before", "edited"))?;
        assert_eq!(store.shared_snapshot(id)?.status.title, "edited");
        assert_eq!(store.at(id, Some(1))?.status.revision, 1);
        Ok(())
    }
    #[test]
    fn independent_editors_hold_only_one_draft_and_stale_saves_fail() -> Result<()> {
        use crate::agent_chat::ChatDraft;
        use crate::agent_chat::ChatEdit;
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().to_owned());
        let actor = ExecutionOrigin::User;
        let id = store
            .create("local".parse()?, "Editors".into(), String::new(), actor)?
            .chat_id;
        let make = |s: &str| {
            ChatDraft::new(
                CallerPrincipal::Human,
                OllamaMessage::new(OllamaMessageRole::User, s.to_owned()),
            )
        };
        let b = make("B");
        let c = make("C");
        for draft in [&b, &c] {
            store.append(
                id,
                None,
                actor,
                ChatChange::Edit(ChatEdit::DraftCreated(draft.clone())),
            )?;
        }
        let editor = store.lock_draft(id, b.id(), false)?;
        let other = ChatStore::new(dir.path().to_owned());
        assert!(other.lock_draft(id, b.id(), false).is_err());
        assert!(
            other
                .append(
                    id,
                    None,
                    actor,
                    ChatChange::Edit(ChatEdit::DraftRemoved(b.id()))
                )
                .is_err()
        );
        let other_editor = other.lock_draft(id, c.id(), false)?;
        other_editor.save(
            actor,
            c.revision,
            c.revised(CallerPrincipal::Human, make("edit C").message.message),
        )?;
        editor.save(
            actor,
            b.revision,
            b.revised(CallerPrincipal::Human, make("edit B").message.message),
        )?;
        drop(editor);
        let next = other.lock_draft(id, b.id(), false)?;
        assert!(
            next.save(
                actor,
                1,
                b.revised(CallerPrincipal::Human, make("stale").message.message)
            )
            .is_err()
        );
        let current = other.snapshot(id)?;
        assert_eq!(
            current.draft(b.id()).unwrap().message.message.content,
            "edit B"
        );
        assert_eq!(
            current.draft(c.id()).unwrap().message.message.content,
            "edit C"
        );
        Ok(())
    }
    #[test]
    fn detached_context_replacement_preserves_prior_messages_and_rejects_steering_races()
    -> Result<()> {
        use crate::agent_chat::ChatContextDraft;
        use crate::agent_chat::ChatEdit;
        use crate::agent_chat::ChatLimits;
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().to_owned());
        let actor = ExecutionOrigin::User;
        let id = store
            .create("local".parse()?, "Draft".into(), String::new(), actor)?
            .chat_id;
        let make = |s: &str| {
            ChatMessage::new(
                actor,
                OllamaMessage::new(OllamaMessageRole::User, s.to_owned()),
            )
        };
        let first = store.append(
            id,
            None,
            actor,
            ChatChange::ReplaceContext(vec![make("earlier")]),
        )?;
        let draft = ChatContextDraft::new(CallerPrincipal::Human, &first);
        store.append(
            id,
            None,
            actor,
            ChatChange::Edit(ChatEdit::ContextDraftCreated(draft.clone())),
        )?;
        let later = store.append(
            id,
            None,
            actor,
            ChatChange::ReplaceContext(vec![make("later"), make("still later")]),
        )?;
        assert_eq!(later.usage(Some(draft.id))?.message_count, 1);
        assert_eq!(later.usage(None)?.message_count, 2);
        store.append(
            id,
            None,
            actor,
            ChatChange::Limits(ChatLimits {
                share_tokens: Some(42),
                context_tokens: Some(1000),
                ..Default::default()
            }),
        )?;
        let commit = ChatChange::Commit {
            draft: draft.id,
            revision: 1,
        };
        let restored = store.append(id, None, actor, commit.clone())?;
        assert_eq!(restored.messages.len(), 1);
        assert_eq!(restored.messages[0].id, first.messages[0].id);
        assert_eq!(restored.limits.share_tokens, Some(42));
        assert_eq!(store.at(id, Some(later.status.revision))?.messages.len(), 2);
        let steered = store.append(
            id,
            None,
            actor,
            ChatChange::Enqueued(QueuedMessage {
                delivery: ChatDelivery::Steer,
                message: make("wait"),
            }),
        )?;
        assert!(store.append(id, None, actor, commit).is_err());
        assert_eq!(store.snapshot(id)?.status.revision, steered.status.revision);
        Ok(())
    }
}
