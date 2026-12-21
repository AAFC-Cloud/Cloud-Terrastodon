use crate::CommandProfileId;
use crate::NotebookEvent;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookSnapshot;
use crate::NotebookSummary;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use jiff::Timestamp;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::BufRead;
use std::io::BufReader;
use std::io::ErrorKind;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;
use tracing::warn;

/// Append-only NDJSON event-sourced store for Cloud Terrastodon Notebooks.
///
/// Each Notebook persists as `<dir>/<notebook-id>.ndjson` containing commands,
/// edits, metadata, and lightweight execution summaries. Full typed Facet outputs
/// and `ShellVariables` remain strictly in memory per session.
#[derive(Debug, Clone)]
pub struct NotebookStore {
    directory: PathBuf,
}

impl NotebookStore {
    pub fn app_home() -> Self {
        Self::new(AppDir::Config.join("agent-chat").join("notebooks"))
    }

    /// Isolate persisted Notebooks under demo-mode account scopes alongside approval stores.
    pub fn for_demo_scope(account: Option<CloudTerrastodonAccountId>) -> Self {
        match account {
            Some(account) => Self::new(
                AppDir::Config
                    .join("agent-chat")
                    .join("demo")
                    .join(account.to_string())
                    .join("notebooks"),
            ),
            None => Self::app_home(),
        }
    }

    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn directory(&self) -> &PathBuf {
        &self.directory
    }

    pub fn notebook_path(&self, id: NotebookId) -> PathBuf {
        self.directory.join(format!("{id}.ndjson"))
    }

    /// Create a new persisted Notebook with an initial `Created` event at revision 0.
    pub fn create(
        &self,
        title: impl Into<String>,
        actor: ExecutionOrigin,
    ) -> Result<NotebookSnapshot> {
        self.create_with_id(NotebookId::new(), title, actor)
    }

    /// Create a new persisted Notebook with a caller-selected [`NotebookId`].
    pub fn create_with_id(
        &self,
        id: NotebookId,
        title: impl Into<String>,
        actor: ExecutionOrigin,
    ) -> Result<NotebookSnapshot> {
        self.create_with_profile(id, title, actor, CommandProfileId::default())
    }

    /// Pin both principals in the initial event, before any cells can run.
    pub fn create_with_profile(
        &self,
        id: NotebookId,
        title: impl Into<String>,
        actor: ExecutionOrigin,
        profile: CommandProfileId,
    ) -> Result<NotebookSnapshot> {
        ensure!(
            actor == ExecutionOrigin::User || profile.follows_active(),
            "Only a user can select a notebook profile"
        );
        let title = title.into();
        let trimmed = title.trim();
        ensure!(!trimmed.is_empty(), "notebook title cannot be blank");
        let path = self.notebook_path(id);
        ensure!(
            !path.exists(),
            "notebook {id} already exists at `{}`",
            path.display()
        );
        let event = NotebookEvent {
            revision: NotebookRevision::INITIAL,
            timestamp: Timestamp::now(),
            actor,
            kind: NotebookEventKind::Created {
                title: trimmed.to_owned(),
                human_profile_id: profile.clone(),
                agent_profile_id: profile,
            },
        };
        fs::create_dir_all(&self.directory)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.directory)?;
        Self::write_event(&path, file.as_file_mut(), &event)?;
        file.persist_noclobber(&path)
            .wrap_err_with(|| format!("creating notebook {id}"))?;
        NotebookSnapshot::replay(id, &[event], None)
    }

    /// Append a new event to an existing Notebook, advancing its [`NotebookRevision`] by 1.
    ///
    /// If a prior crash left a torn trailing NDJSON fragment at EOF, truncates
    /// back to the last valid newline boundary before appending the new event.
    pub fn append_event(
        &self,
        id: NotebookId,
        actor: ExecutionOrigin,
        kind: NotebookEventKind,
    ) -> Result<NotebookEvent> {
        let path = self.notebook_path(id);
        // Append and delete serialize on the same journal. An editor holding
        // an obsolete snapshot must never recreate a deleted notebook.
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .wrap_err_with(|| format!("opening notebook {id} for editing"))?;
        file.lock()?;
        let (events, truncate_offset) = Self::read_events(&file, id, &path)?;
        if let Some(offset) = truncate_offset {
            file.set_len(offset).wrap_err_with(|| {
                format!(
                    "truncating torn trailing line in notebook log `{}` to {offset} bytes",
                    path.display()
                )
            })?;
        }
        let last_revision = events
            .last()
            .ok_or_else(|| eyre!("notebook {id} does not exist"))?
            .revision;
        let event = NotebookEvent {
            revision: last_revision.next(),
            timestamp: Timestamp::now(),
            actor,
            kind,
        };
        file.seek(SeekFrom::End(0))?;
        Self::write_event(&path, &mut file, &event)?;
        Ok(event)
    }

    /// Load all valid append-only events for `id`.
    ///
    /// Tolerates a torn/truncated trailing line caused by an abrupt process crash
    /// by recovering all preceding complete events and logging a warning. Corruption
    /// in any non-final line fails fast with line-number context.
    pub fn load_events(&self, id: NotebookId) -> Result<Vec<NotebookEvent>> {
        let path = self.notebook_path(id);
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(eyre!("notebook {id} was not found"));
            }
            Err(error) => {
                return Err(error)
                    .wrap_err_with(|| format!("opening notebook log `{}`", path.display()));
            }
        };
        file.lock_shared()?;
        Ok(Self::read_events(&file, id, &path)?.0)
    }

    /// Permanently remove the notebook journal only if it is still at the
    /// reviewed revision. Independent audit logs and other notebooks are retained.
    pub fn delete(&self, id: NotebookId, expected: NotebookRevision) -> Result<()> {
        let path = self.notebook_path(id);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .wrap_err_with(|| format!("opening notebook {id} for deletion"))?;
        file.try_lock().wrap_err_with(|| {
            format!("Notebook {id} is busy. Retry when the current edit finishes")
        })?;
        let (events, _) = Self::read_events(&file, id, &path)?;
        ensure!(
            events
                .last()
                .is_some_and(|event| event.revision == expected),
            "Notebook {id} changed since revision {expected}. Refresh and review it before deleting"
        );
        fs::remove_file(&path).wrap_err_with(|| format!("permanently deleting notebook {id}"))
    }

    fn read_events(
        file: &File,
        id: NotebookId,
        path: &Path,
    ) -> Result<(Vec<NotebookEvent>, Option<u64>)> {
        let mut reader = BufReader::new(file);
        let mut raw_lines: Vec<(usize, u64, String)> = Vec::new();
        let mut offset = 0_u64;
        let mut line_number = 0_usize;
        loop {
            let mut buf = String::new();
            let bytes = reader
                .read_line(&mut buf)
                .wrap_err_with(|| format!("reading notebook log `{}`", path.display()))?;
            if bytes == 0 {
                break;
            }
            line_number += 1;
            let end_offset = offset + bytes as u64;
            if !buf.trim().is_empty() {
                raw_lines.push((line_number, end_offset, buf));
            }
            offset = end_offset;
        }
        let total = raw_lines.len();
        let mut events = Vec::with_capacity(total);
        let mut last_valid_offset = 0_u64;
        let mut torn_tail = false;
        for (position, (line_number, end_offset, line)) in raw_lines.into_iter().enumerate() {
            match facet_json::from_str::<NotebookEvent>(line.trim()) {
                Ok(event) => {
                    events.push(event);
                    last_valid_offset = end_offset;
                }
                Err(error) if position + 1 == total && !events.is_empty() => {
                    torn_tail = true;
                    warn!(
                        notebook_id = %id,
                        line_number,
                        error = %error,
                        "Ignoring torn trailing line in notebook NDJSON event log"
                    );
                }
                Err(error) => {
                    return Err(error).wrap_err_with(|| {
                        format!(
                            "parsing line {line_number} of notebook event log `{}`",
                            path.display()
                        )
                    });
                }
            }
        }
        ensure!(
            !events.is_empty(),
            "notebook event log `{}` contained no valid events",
            path.display()
        );
        Ok((events, torn_tail.then_some(last_valid_offset)))
    }

    /// Wait for events after `after` and return the next actual changes.
    ///
    /// With no cursor, every retained event is returned. A cursor equal to the
    /// latest revision waits for an append instead of repeating the current log.
    pub async fn watch_events(
        &self,
        id: NotebookId,
        after: Option<NotebookRevision>,
        scope: &CancellationScope,
    ) -> Result<Vec<NotebookEvent>> {
        self.watch_events_for_origin(id, after, ExecutionOrigin::User, scope)
            .await
    }

    /// Wait for changes the caller can read. Replay disclosure changes before
    /// the cursor too, using the same log read as the returned events.
    pub(crate) async fn watch_events_for_origin(
        &self,
        id: NotebookId,
        after: Option<NotebookRevision>,
        origin: ExecutionOrigin,
        scope: &CancellationScope,
    ) -> Result<Vec<NotebookEvent>> {
        let mut cursor = after;
        crate::event_watch::wait_for_change_sync(scope, || {
            let mut events = self.load_events(id)?;
            let latest = events
                .last()
                .map(|event| event.revision)
                .unwrap_or(NotebookRevision::INITIAL);
            if let Some(after) = cursor {
                ensure!(after <= latest, "unknown notebook revision {after}");
                if after == latest {
                    return Ok(None);
                }
            }
            if origin == ExecutionOrigin::Agent {
                Self::retain_shared_events(id, &mut events)?;
            }
            events.retain(|event| cursor.is_none_or(|after| event.revision > after));
            cursor = Some(latest);
            Ok((!events.is_empty()).then_some(events))
        })
        .await
    }

    fn retain_shared_events(id: NotebookId, events: &mut Vec<NotebookEvent>) -> Result<()> {
        // Only expose a payload if the cell was shared at that revision
        // and remains shared now. A removal or revocation still lets prior
        // subscribers discard their view of that cell.
        let shared_now = NotebookSnapshot::replay(id, events, None)?
            .cells
            .into_iter()
            .filter(|cell| cell.disclosure.allows_agent_read())
            .map(|cell| cell.id)
            .collect::<HashSet<_>>();
        let mut shared_then = HashSet::new();
        events.retain_mut(|event| match &mut event.kind {
            NotebookEventKind::CellInserted {
                cell_id,
                disclosure,
                ..
            } => {
                if disclosure.allows_agent_read() {
                    shared_then.insert(*cell_id);
                    shared_now.contains(cell_id)
                } else {
                    shared_then.remove(cell_id);
                    false
                }
            }
            NotebookEventKind::CellDisclosureChanged {
                cell_id,
                disclosure,
            } => {
                if disclosure.allows_agent_read() {
                    shared_then.insert(*cell_id);
                    shared_now.contains(cell_id)
                } else {
                    shared_then.remove(cell_id)
                }
            }
            NotebookEventKind::CellRemoved { cell_id } => shared_then.remove(cell_id),
            NotebookEventKind::CellUpdated { cell_id, .. }
            | NotebookEventKind::CellMoved { cell_id, .. }
            | NotebookEventKind::CellExecuted { cell_id, .. } => {
                shared_then.contains(cell_id) && shared_now.contains(cell_id)
            }
            NotebookEventKind::RevisionRestored { cells, .. } => {
                shared_then = cells
                    .iter()
                    .filter(|cell| cell.disclosure.allows_agent_read())
                    .map(|cell| cell.id)
                    .collect();
                cells.retain(|cell| {
                    cell.disclosure.allows_agent_read() && shared_now.contains(&cell.id)
                });
                true
            }
            NotebookEventKind::Created { .. }
            | NotebookEventKind::Renamed { .. }
            | NotebookEventKind::ProfileChanged { .. }
            | NotebookEventKind::RuleProfileSelected { .. } => true,
        });
        Ok(())
    }

    /// Materialize a Notebook snapshot at `revision` (or latest when `None`).
    pub fn snapshot(
        &self,
        id: NotebookId,
        revision: Option<NotebookRevision>,
    ) -> Result<NotebookSnapshot> {
        let events = self.load_events(id)?;
        NotebookSnapshot::replay(id, &events, revision)
    }

    /// Non-destructively restore `target_revision` as a brand-new revision on `id`.
    pub fn restore_revision(
        &self,
        id: NotebookId,
        target_revision: NotebookRevision,
        actor: ExecutionOrigin,
    ) -> Result<NotebookSnapshot> {
        let historical = self.snapshot(id, Some(target_revision))?;
        self.append_event(
            id,
            actor,
            NotebookEventKind::RevisionRestored {
                from_revision: target_revision,
                cells: historical.cells,
            },
        )?;
        self.snapshot(id, None)
    }

    /// Fork `source_id` at `revision` (or latest) into a new independent Notebook.
    pub fn fork(
        &self,
        source_id: NotebookId,
        revision: Option<NotebookRevision>,
        new_title: impl Into<String>,
        actor: ExecutionOrigin,
    ) -> Result<NotebookSnapshot> {
        let source = self.snapshot(source_id, revision)?;
        let created =
            self.create_with_profile(NotebookId::new(), new_title, actor, source.human_profile_id)?;
        if !source.cells.is_empty() {
            self.append_event(
                created.id,
                actor,
                NotebookEventKind::RevisionRestored {
                    from_revision: source.revision,
                    cells: source.cells,
                },
            )?;
        }
        self.snapshot(created.id, None)
    }

    /// List all persisted Notebooks in this store, newest updated first.
    pub fn list(&self) -> Result<Vec<NotebookSummary>> {
        let entries = match fs::read_dir(&self.directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!("listing notebooks directory `{}`", self.directory.display())
                });
            }
        };
        let mut summaries = Vec::new();
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("ndjson") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(id) = stem.parse::<NotebookId>() else {
                continue;
            };
            match self.snapshot(id, None) {
                Ok(snapshot) => summaries.push(NotebookSummary::from(&snapshot)),
                Err(error) => {
                    warn!(notebook_id = %id, error = %error, "Skipping unreadable notebook log");
                }
            }
        }
        summaries.sort_by_key(|summary| Reverse(summary.updated_at));
        Ok(summaries)
    }

    fn write_event(path: &Path, file: &mut File, event: &NotebookEvent) -> Result<()> {
        let mut line =
            facet_json::to_string(event).wrap_err("encoding notebook event to NDJSON")?;
        line.push('\n');
        file.write_all(line.as_bytes())
            .wrap_err_with(|| format!("appending event to notebook log `{}`", path.display()))?;
        file.flush()
            .wrap_err_with(|| format!("flushing notebook log `{}`", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::NotebookStore;
    use crate::NotebookCellDisclosure;
    use crate::NotebookCellExecutionSummary;
    use crate::NotebookCellId;
    use crate::NotebookCellKind;
    use crate::NotebookCellResult;
    use crate::NotebookEventKind;
    use crate::NotebookRevision;
    use crate::NotebookSessionOutputs;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use eyre::Result;
    use jiff::Timestamp;
    use std::fs::OpenOptions;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn deletion_checks_the_reviewed_notebook_and_never_resurrects_a_stale_editor() -> Result<()> {
        let dir = tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let actor = ExecutionOrigin::User;
        let notebook = store.create("Same title", actor)?;
        let keep = store.create("Same title", actor)?;
        let rename = || {
            store.append_event(
                notebook.id,
                actor,
                NotebookEventKind::Renamed {
                    title: "New title".into(),
                },
            )
        };
        let last = rename()?;
        assert!(store.delete(notebook.id, notebook.revision).is_err());
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(store.notebook_path(notebook.id))?;
        file.lock()?;
        assert!(store.delete(notebook.id, last.revision).is_err());
        drop(file);
        assert_eq!(store.snapshot(notebook.id, None)?.title, "New title");
        store.delete(notebook.id, last.revision)?;
        assert!(rename().is_err());
        assert!(!store.notebook_path(notebook.id).try_exists()?);
        assert_eq!(store.snapshot(keep.id, None)?.title, "Same title");
        Ok(())
    }

    #[test]
    fn append_only_ndjson_replays_revisions_tolerates_torn_tail_and_keeps_heavy_outputs_in_memory()
    -> Result<()> {
        let dir = tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));

        let created = store.create("Access Review", ExecutionOrigin::User)?;
        assert_eq!(created.revision, NotebookRevision::new(0));
        assert!(created.cells.is_empty());

        let cell_a = NotebookCellId::new();
        let ev1 = store.append_event(
            created.id,
            ExecutionOrigin::User,
            NotebookEventKind::CellInserted {
                cell_id: cell_a,
                index: 0,
                kind: NotebookCellKind::Code,
                name: Some("fetch-groups".parse()?),
                source: "$groups = echo sample".to_owned(),
                disclosure: NotebookCellDisclosure::Private,
            },
        )?;
        assert_eq!(ev1.revision, NotebookRevision::new(1));

        let ev2 = store.append_event(
            created.id,
            ExecutionOrigin::User,
            NotebookEventKind::CellUpdated {
                cell_id: cell_a,
                source: "$groups = echo refined".to_owned(),
                name: None,
            },
        )?;
        assert_eq!(ev2.revision, NotebookRevision::new(2));

        let ev3 = store.append_event(
            created.id,
            ExecutionOrigin::User,
            NotebookEventKind::CellExecuted {
                cell_id: cell_a,
                summary: NotebookCellExecutionSummary {
                    executed_at: Timestamp::now(),
                    actor: ExecutionOrigin::User,
                    command: "$groups = echo refined".to_owned(),
                    succeeded: true,
                    output_shape: Some("String".to_owned()),
                    row_count: Some(1),
                    preview: Some("refined".to_owned()),
                    error_summary: None,
                    assigned_variables: vec!["groups".to_owned()],
                    referenced_variables: Vec::new(),
                },
            },
        )?;
        assert_eq!(ev3.revision, NotebookRevision::new(3));

        // Full heavy Facet outputs stay strictly in memory in NotebookSessionOutputs.
        let session_outputs = NotebookSessionOutputs::default();
        let heavy_payload = "x".repeat(64_000);
        session_outputs.record(
            created.id,
            cell_a,
            Some(ev3.revision),
            "$groups = echo refined",
            NotebookCellResult::Success(CliOutput::facet(heavy_payload.clone())),
        );
        let disk_contents = std::fs::read_to_string(store.notebook_path(created.id))?;
        assert!(
            !disk_contents.contains(&heavy_payload),
            "heavy Facet outputs must never be persisted to the NDJSON event log"
        );
        assert!(
            session_outputs
                .get(created.id, cell_a, Some(ev3.revision), None)
                .is_some()
        );

        // Simulate a crash leaving a torn trailing NDJSON line.
        let mut raw_file = OpenOptions::new()
            .append(true)
            .open(store.notebook_path(created.id))?;
        raw_file.write_all(
            b"{\"revision\":4,\"timestamp\":\"2026-12-11T00:00:00Z\",\"actor\":\"user\",\"kind\":{",
        )?;
        drop(raw_file);

        // Reload tolerates torn tail and replays every historical revision accurately.
        let r0 = store.snapshot(created.id, Some(NotebookRevision::new(0)))?;
        assert!(r0.cells.is_empty());

        let r1 = store.snapshot(created.id, Some(NotebookRevision::new(1)))?;
        assert_eq!(r1.cells.len(), 1);
        assert_eq!(r1.cells[0].source, "$groups = echo sample");
        assert_eq!(r1.cells[0].produces_variables, ["groups"]);

        let r2 = store.snapshot(created.id, Some(NotebookRevision::new(2)))?;
        assert_eq!(r2.cells[0].source, "$groups = echo refined");
        assert!(r2.cells[0].last_execution.is_none());

        let latest = store.snapshot(created.id, None)?;
        assert_eq!(latest.revision, NotebookRevision::new(3));
        assert!(latest.cells[0].last_execution.is_some());

        // Restore revision 1 appends revision 4 without losing history.
        let restored =
            store.restore_revision(created.id, NotebookRevision::new(1), ExecutionOrigin::User)?;
        assert_eq!(restored.revision, NotebookRevision::new(4));
        assert_eq!(restored.cells[0].source, "$groups = echo sample");

        // Fork creates a separate notebook with its own ID.
        let forked = store.fork(
            created.id,
            Some(NotebookRevision::new(2)),
            "Access Review Fork",
            ExecutionOrigin::User,
        )?;
        assert_ne!(forked.id, created.id);
        assert_eq!(forked.cells[0].source, "$groups = echo refined");
        assert_eq!(store.list()?.len(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn event_watch_replays_after_a_revision_and_waits_for_the_next_append() -> Result<()> {
        let dir = tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let created = store.create("Watch", ExecutionOrigin::User)?;
        store.append_event(
            created.id,
            ExecutionOrigin::User,
            NotebookEventKind::Renamed {
                title: "Watched".to_owned(),
            },
        )?;
        let token = teamy_cancellation::CancellationToken::new();
        token
            .with_async_scope(async |scope| {
                let all = store
                    .watch_events(created.id, None, &scope)
                    .await
                    .expect("replay retained events");
                assert_eq!(all.len(), 2);
                assert_eq!(all[1].revision, NotebookRevision::new(1));

                let writer = store.clone();
                let id = created.id;
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                    writer
                        .append_event(
                            id,
                            ExecutionOrigin::User,
                            NotebookEventKind::Renamed {
                                title: "Again".to_owned(),
                            },
                        )
                        .expect("append during watch");
                });
                let next = store
                    .watch_events(created.id, Some(NotebookRevision::new(1)), &scope)
                    .await
                    .expect("wait for next event");
                assert_eq!(next.len(), 1);
                assert_eq!(next[0].revision, NotebookRevision::new(2));
                eyre::Ok(())
            })
            .await?;
        Ok(())
    }
}
