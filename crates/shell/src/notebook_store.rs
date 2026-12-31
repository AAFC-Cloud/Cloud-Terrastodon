use crate::CommandProfileId;
use crate::NotebookDataChange;
use crate::NotebookDataCursor;
use crate::NotebookDataStatus;
use crate::NotebookEvent;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookSnapshot;
use crate::NotebookSummary;
use crate::ShellVariables;
use crate::notebook_data_write::NotebookDataWrite;
use crate::notebook_local_data::NotebookLocalData;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_pathing::local_notebook_directory;
use cloud_terrastodon_pathing::roaming_data_directory;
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
/// Each .ctnb journal is independent of its optional machine-local data.
#[derive(Debug, Clone)]
pub struct NotebookStore {
    directory: PathBuf,
    local: PathBuf,
}

impl NotebookStore {
    pub fn app_home() -> Self {
        Self::for_demo_scope(None)
    }

    pub fn for_demo_scope(account: Option<CloudTerrastodonAccountId>) -> Self {
        Self::scoped(
            roaming_data_directory().to_owned(),
            local_notebook_directory(),
            account,
        )
    }

    fn scoped(
        data: PathBuf,
        mut local: PathBuf,
        account: Option<CloudTerrastodonAccountId>,
    ) -> Self {
        let mut directory = data.join("notebooks");
        if let Some(account) = account {
            let suffix = Path::new("demo").join(account.to_string());
            directory.push(&suffix);
            local.push(&suffix);
        }
        Self { directory, local }
    }

    /// Embedded stores keep both roots within the caller's isolated directory.
    pub fn new(directory: PathBuf) -> Self {
        Self {
            local: directory.join("local"),
            directory,
        }
    }

    pub fn data_path(&self, id: NotebookId) -> PathBuf {
        self.local.join(format!("{id}.ctnb.data"))
    }

    // A single machine-local deletion barrier closes the Windows gap between
    // unlocking a journal and removing it. Writers share this barrier and take
    // their own journal exclusively. Readers only need a shared journal lock.
    fn coordinate(&self, deleting: bool) -> Result<File> {
        fs::create_dir_all(&self.local)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.local.join("notebooks.lock"))?;
        if deleting {
            lock.lock()?;
        } else {
            lock.lock_shared()?;
        }
        Ok(lock)
    }

    pub(crate) fn retry_sharing(
        mut operation: impl FnMut() -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        for delay in [10, 25, 50, 100, 200] {
            match operation() {
                Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                    std::thread::sleep(std::time::Duration::from_millis(delay))
                }
                result => return result,
            }
        }
        operation()
    }

    pub fn directory(&self) -> &PathBuf {
        &self.directory
    }

    pub fn notebook_path(&self, id: NotebookId) -> PathBuf {
        self.directory.join(format!("{id}.ctnb"))
    }

    fn read_data(&self, id: NotebookId) -> Result<(NotebookLocalData, u64)> {
        let path = self.data_path(id);
        if !path.try_exists()? {
            return Ok((NotebookLocalData::empty(id), 0));
        }
        let bytes = fs::read(path)?;
        let data: NotebookLocalData =
            facet_json::from_slice(&bytes).wrap_err("Reading saved notebook data")?;
        ensure!(
            data.notebook == id && data.format_version == 2,
            "Wrong notebook or unsupported local data version"
        );
        Ok((data, bytes.len() as u64))
    }

    fn read_journal(&self, id: NotebookId) -> Result<File> {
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
        Ok(file)
    }

    pub fn data_status(&self, id: NotebookId) -> Result<NotebookDataStatus> {
        let _journal = self.read_journal(id)?;
        let (data, bytes) = self.read_data(id)?;
        Ok(NotebookDataStatus::read(&data, bytes))
    }

    pub fn restore_values(&self, snapshot: &NotebookSnapshot) -> Result<ShellVariables> {
        Ok(self.restore_with_status(snapshot)?.0)
    }

    pub fn restore_with_status(
        &self,
        snapshot: &NotebookSnapshot,
    ) -> Result<(ShellVariables, NotebookDataStatus)> {
        let (mut data, bytes) = {
            let file = self.read_journal(snapshot.id)?;
            let current =
                Self::read_events(&file, snapshot.id, &self.notebook_path(snapshot.id))?.0;
            ensure!(
                current
                    .last()
                    .is_some_and(|e| e.revision == snapshot.revision),
                "Notebook changed during restore"
            );
            self.read_data(snapshot.id)?
        };
        data.retain_current(snapshot);
        Ok((
            data.restore(snapshot)?,
            NotebookDataStatus::read(&data, bytes),
        ))
    }

    pub fn save_changes(
        &self,
        id: NotebookId,
        changes: &[NotebookDataChange],
        cursor: &mut NotebookDataCursor,
    ) -> Result<NotebookSnapshot> {
        let _lock = self.coordinate(false)?;
        let path = self.notebook_path(id);
        let file = OpenOptions::new().read(true).write(true).open(&path)?;
        file.lock()?;
        let snapshot = NotebookSnapshot::replay(id, &Self::read_events(&file, id, &path)?.0, None)?;
        if let Some(write) = self.prepare_data(&snapshot, changes, Some(cursor))? {
            let (status, errors) = write.publish(&self.data_path(id))?;
            cursor.committed(status);
            ensure!(
                errors.is_empty(),
                "Could not persist notebook values: {}",
                errors.join(", ")
            );
        }
        Ok(snapshot)
    }

    fn prepare_data(
        &self,
        snapshot: &NotebookSnapshot,
        changes: &[NotebookDataChange],
        cursor: Option<&NotebookDataCursor>,
    ) -> Result<Option<NotebookDataWrite>> {
        let exists = self.data_path(snapshot.id).try_exists()?;
        if !exists
            && snapshot.saved_variables.is_empty()
            && !snapshot.cells.iter().any(|cell| cell.save_results)
        {
            return Ok(None);
        }
        let (mut data, _) = self.read_data(snapshot.id)?;
        if !data.begin_change(snapshot, cursor, changes)? {
            return Ok(None);
        }
        let mut errors = Vec::new();
        for change in changes {
            data.apply(snapshot, change, &mut errors)?;
        }
        data.retain_current(snapshot);
        Ok(Some(NotebookDataWrite::prepare(
            &self.local,
            &data,
            errors,
        )?))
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
        let _lock = self.coordinate(false)?;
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
        self.append(id, actor, kind, &[], None)
    }

    pub fn append_with_values(
        &self,
        id: NotebookId,
        actor: ExecutionOrigin,
        kind: NotebookEventKind,
        changes: &[NotebookDataChange],
        cursor: &mut NotebookDataCursor,
    ) -> Result<NotebookEvent> {
        self.append(id, actor, kind, changes, Some(cursor))
    }

    fn append(
        &self,
        id: NotebookId,
        actor: ExecutionOrigin,
        mut kind: NotebookEventKind,
        changes: &[NotebookDataChange],
        cursor: Option<&mut NotebookDataCursor>,
    ) -> Result<NotebookEvent> {
        ensure!(
            changes.is_empty() || actor == ExecutionOrigin::User,
            "Only users can save notebook values"
        );
        if let NotebookEventKind::CellExecuted { summary, .. } = &mut kind {
            summary.preview = None;
        }
        ensure!(
            actor == ExecutionOrigin::User
                || !matches!(
                    kind,
                    NotebookEventKind::SavedVariableRenamed { .. }
                        | NotebookEventKind::SaveResults { .. }
                        | NotebookEventKind::SaveVariable { .. }
                ),
            "Only users can set notebook persistence"
        );
        let _lock = self.coordinate(false)?;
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
        let data = if !changes.is_empty()
            || (matches!(
                event.kind,
                NotebookEventKind::CellUpdated { .. }
                    | NotebookEventKind::CellRemoved { .. }
                    | NotebookEventKind::RevisionRestored { .. }
                    | NotebookEventKind::SaveResults { .. }
                    | NotebookEventKind::SaveVariable { .. }
                    | NotebookEventKind::SavedVariableRenamed { .. }
            ) && self.data_path(id).try_exists()?)
        {
            let mut snapshot = NotebookSnapshot::replay(id, &events, None)?;
            snapshot.apply(&event);
            let write = self.prepare_data(&snapshot, changes, cursor.as_deref())?;
            if let Some(write) = &write
                && !matches!(event.kind, NotebookEventKind::CellExecuted { .. })
            {
                ensure!(
                    write.errors.is_empty(),
                    "Could not persist notebook values: {}",
                    write.errors.join(", ")
                );
            }
            write
        } else {
            None
        };

        // Readers hold a shared journal lock across both reads. Roll back the
        // appended line before releasing our lock if local replacement fails.
        let offset = file.seek(SeekFrom::End(0))?;
        let commit = || -> Result<_> {
            Self::write_event(&path, &mut file, &event)?;
            data.map(|write| write.publish(&self.data_path(id)))
                .transpose()
        };
        match commit() {
            Ok(Some((status, errors))) => {
                if let Some(cursor) = cursor {
                    cursor.committed(status);
                }
                // A completed execution is still history when one value cannot
                // be captured. Its stale prior snapshot has been invalidated.
                ensure!(
                    errors.is_empty(),
                    "Could not persist notebook values: {}",
                    errors.join(", ")
                );
            }
            Ok(None) => {}
            Err(error) => {
                file.set_len(offset)
                    .and_then(|_| file.sync_data())
                    .wrap_err_with(|| format!("Rolling back notebook append after {error:#}"))?;
                return Err(error);
            }
        }
        Ok(event)
    }

    /// Readers share the journal lock and never create coordination files.
    pub fn load_events(&self, id: NotebookId) -> Result<Vec<NotebookEvent>> {
        let file = self.read_journal(id)?;
        Ok(Self::read_events(&file, id, &self.notebook_path(id))?.0)
    }

    /// Permanently remove the notebook journal only if it is still at the
    /// reviewed revision. Independent audit logs and other notebooks are retained.
    pub fn delete(&self, id: NotebookId, expected: NotebookRevision) -> Result<()> {
        let _lock = self.coordinate(true)?;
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
        drop(file);
        let data = self.data_path(id);
        if data.try_exists()? {
            Self::retry_sharing(|| fs::remove_file(&data))?;
        }
        Self::retry_sharing(|| fs::remove_file(&path))
            .wrap_err_with(|| format!("permanently deleting notebook {id}"))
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
            NotebookEventKind::SavedVariableRenamed { .. }
            | NotebookEventKind::SaveResults { .. }
            | NotebookEventKind::SaveVariable { .. } => false,
            NotebookEventKind::RevisionRestored {
                cells,
                saved_variables,
                ..
            } => {
                saved_variables.clear();
                for cell in cells.iter_mut() {
                    cell.save_results = false;
                }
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
                saved_variables: historical.saved_variables,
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
        if !source.cells.is_empty() || !source.saved_variables.is_empty() {
            self.append_event(
                created.id,
                actor,
                NotebookEventKind::RevisionRestored {
                    from_revision: source.revision,
                    saved_variables: source.saved_variables,
                    cells: source.cells,
                },
            )?;
        }
        self.snapshot(created.id, None)
    }

    /// List all persisted Notebooks in this store, newest updated first.
    pub fn list(&self) -> Result<Vec<NotebookSummary>> {
        let mut ids = HashSet::new();
        if self.directory.try_exists()? {
            for entry in fs::read_dir(&self.directory)? {
                let path = entry?.path();
                if path.extension().is_some_and(|ext| ext == "ctnb")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && let Ok(id) = stem.parse::<NotebookId>()
                {
                    ids.insert(id);
                }
            }
        }
        let mut summaries = Vec::new();
        for id in ids {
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
    use crate::NotebookDataChange;
    use crate::NotebookDataCursor;
    use crate::NotebookEventKind;
    use crate::NotebookRevision;
    use crate::NotebookSessionOutputs;
    use crate::ShellVariables;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use eyre::Result;
    use jiff::Timestamp;
    use std::fs::OpenOptions;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn notebook_persistence_reopens_typed_bindings_and_clears_independently() -> Result<()> {
        let dir = tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let actor = ExecutionOrigin::User;
        let id = store.create("Offline", actor)?.id;
        let cell = NotebookCellId::new();
        let source = "var set sample";
        store.append_event(
            id,
            actor,
            NotebookEventKind::CellInserted {
                cell_id: cell,
                index: 0,
                kind: NotebookCellKind::Code,
                name: None,
                source: source.into(),
                disclosure: NotebookCellDisclosure::Private,
            },
        )?;
        assert!(!store.data_path(id).exists());
        let mut vars = ShellVariables::default();
        vars.set(
            "sample",
            CliOutput::facet("local-sentinel".to_string())
                .with_max_share_tokens(17)
                .with_provenance(cloud_terrastodon_execution::ValueProvenance::new().mark_hidden()),
        )?;
        vars.notebook_outputs.record(
            id,
            cell,
            None,
            source,
            NotebookCellResult::Success(CliOutput::facet(vec![1u64, 2])),
        );
        store.append_with_values(
            id,
            actor,
            NotebookEventKind::SaveResults {
                cells: vec![cell],
                enabled: true,
            },
            &[NotebookDataChange::cell(
                id,
                cell,
                source,
                &vars,
                &["sample".into()],
            )],
            &mut NotebookDataCursor::default(),
        )?;
        assert!(!std::fs::read_to_string(store.notebook_path(id))?.contains("local-sentinel"));
        let (data, _) = store.read_data(id)?;
        assert_eq!(data.payloads.len(), 2);
        assert!(
            data.payloads
                .values()
                .all(|raw| raw.as_ref().starts_with('{'))
        );
        assert!(
            data.payloads
                .values()
                .any(|raw| raw.as_ref().contains("\"json\":[1,2]"))
        );
        let reload = || store.restore_values(&store.snapshot(id, None)?);
        let restored = reload()?;
        assert!(restored.restore_errors.is_empty());
        assert!(
            restored
                .get("sample")
                .unwrap()
                .provenance()
                .has_hidden_content()
        );
        assert_eq!(restored.get("sample").unwrap().max_share_tokens(), Some(17));
        let output = restored
            .notebook_outputs
            .get(id, cell, None, Some(source))
            .unwrap();
        let NotebookCellResult::Success(value) = output.as_ref() else {
            panic!()
        };
        assert_eq!(value.peek_facet().unwrap().get::<Vec<u64>>()?, &[1, 2]);
        store.append_event(
            id,
            actor,
            NotebookEventKind::SaveVariable {
                name: "sample".into(),
                enabled: true,
            },
        )?;
        let mut cursor = NotebookDataCursor::new(store.data_status(id)?);
        store.save_changes(id, &[NotebookDataChange::ClearCell(cell)], &mut cursor)?;
        assert!(reload()?.get("sample").is_some());
        assert!(
            reload()?
                .notebook_outputs
                .get(id, cell, None, None)
                .is_none()
        );
        let mut agent = reload()?;
        agent.restrict_for_agent();
        assert!(agent.get("sample").is_none());
        let mut stale_cursor = NotebookDataCursor::new(store.data_status(id)?);
        let stale = NotebookDataChange::variable("sample".into(), &vars);
        store.save_changes(
            id,
            &[NotebookDataChange::ClearVariable("sample".into())],
            &mut cursor,
        )?;
        assert!(store.save_changes(id, &[stale], &mut stale_cursor).is_err());
        assert!(reload()?.get("sample").is_none());
        assert_eq!(store.snapshot(id, None)?.saved_variables, vec!["sample"]);
        assert!(!std::fs::read_to_string(store.data_path(id))?.contains("local-sentinel"));
        Ok(())
    }

    #[test]
    fn notebook_persistence_isolates_demo_roots_and_preserves_corrupt_files() -> Result<()> {
        let dir = tempdir()?;
        let data = dir.path().join("data");
        let local = dir.path().join("local/notebooks");
        let account = "30000000-0000-4000-8000-000000000003".parse()?;
        let normal = NotebookStore::scoped(data.clone(), local.clone(), None);
        let demo = NotebookStore::scoped(data.clone(), local.clone(), Some(account));
        let original = demo.create("Generated demo", ExecutionOrigin::User)?;
        let id = original.id;
        let suffix = std::path::Path::new("demo").join(account.to_string());
        assert_eq!(demo.directory, data.join("notebooks").join(&suffix));
        assert_eq!(demo.local, local.join(&suffix));
        demo.append_event(
            id,
            ExecutionOrigin::User,
            NotebookEventKind::SaveVariable {
                name: "before".into(),
                enabled: true,
            },
        )?;
        assert!(normal.list()?.is_empty());
        let mut values = ShellVariables::default();
        values.set("before", CliOutput::facet(1_u64))?;
        let mut cursor = NotebookDataCursor::default();
        demo.save_changes(
            id,
            &[NotebookDataChange::variable("before".into(), &values)],
            &mut cursor,
        )?;
        demo.append_with_values(
            id,
            ExecutionOrigin::User,
            NotebookEventKind::SavedVariableRenamed {
                from: "before".into(),
                to: "after".into(),
            },
            &[NotebookDataChange::Rename {
                from: "before".into(),
                to: "after".into(),
                value: Box::new(values.get("before").unwrap().clone_value()),
            }],
            &mut cursor,
        )?;
        let current = demo.snapshot(id, None)?;
        let restored = demo.restore_values(&current)?;
        assert!(restored.get("before").is_none() && restored.get("after").is_some());
        let fork = demo.fork(id, None, "Copy", ExecutionOrigin::User)?;
        assert_eq!(fork.saved_variables, current.saved_variables);
        assert!(!demo.data_path(fork.id).exists());
        std::fs::write(demo.data_path(id), b"interrupted")?;
        assert!(demo.restore_values(&current).is_err());
        assert!(
            demo.save_changes(id, &[NotebookDataChange::Clear], &mut cursor)
                .is_err()
        );
        assert_eq!(std::fs::read(demo.data_path(id))?, b"interrupted");
        assert!(demo.snapshot(id, None).is_ok());
        Ok(())
    }

    #[test]
    fn deletion_removes_saved_data() -> Result<()> {
        let dir = tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let other = store.create("Other", ExecutionOrigin::User)?;
        std::fs::create_dir_all(&store.local)?;
        std::fs::write(store.data_path(other.id), b"saved")?;
        store.delete(other.id, other.revision)?;
        assert!(!store.data_path(other.id).exists());
        Ok(())
    }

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
