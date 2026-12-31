use crate::capture_gui_failure::capture_gui_failure;
use crate::notebook_cell::NotebookCell;
use crate::notebook_cell::NotebookCellTrust;
use crate::notebook_permissions_cache::NotebookPermissionsCache;
use crate::notebook_permissions_filter::NotebookPermissionsFilter;
use crate::notebook_permissions_sort::NotebookPermissionsSort;
use crate::notebook_run_all::NotebookRunAll;
use crate::notebook_write_queue::NotebookWriteQueue;
use crate::notebook_write_queue::Receipt;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use cloud_terrastodon_shell::NotebookCellExecutionSummary;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookDataChange;
use cloud_terrastodon_shell::NotebookDataStatus;
use cloud_terrastodon_shell::NotebookEventKind;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookRevision;
use cloud_terrastodon_shell::NotebookSnapshot;
use cloud_terrastodon_shell::NotebookStore;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_shell::ShellVariables;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Button;
use eframe::egui::Context;
use eframe::egui::Ui;
use eyre::Result;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::TryRecvError;
use std::time::Instant;
use teamy_tracing::DiagnosticReport;

/// Live editing, variable, and execution state for one persisted Notebook.
pub(crate) struct NotebookWorkspace {
    ctx: Context,
    pub id: NotebookId,
    pub title: String,
    pub title_draft: String,
    pub revision: NotebookRevision,
    pub human_profile_id: CommandProfileId,
    pub agent_profile_id: CommandProfileId,
    pub variables: ShellVariables,
    pub saved_variables: Vec<String>,
    pub data_status: NotebookDataStatus,
    pub cells: Vec<NotebookCell>,
    pub run_all: NotebookRunAll,
    pub finished_runs: HashMap<
        cloud_terrastodon_shell::NotebookRunId,
        cloud_terrastodon_shell::NotebookSessionStatus,
    >,
    pub history_selected_revision: Option<NotebookRevision>,
    pub permissions_sort: NotebookPermissionsSort,
    pub permissions_search: String,
    pub permissions_write_only: bool,
    pub permissions_filter: NotebookPermissionsFilter,
    pub permission_change: Option<std::sync::mpsc::Receiver<Result<()>>>,
    pub permissions_cache: Option<Arc<NotebookPermissionsCache>>,
    pub permissions_generation: u64,
    pub import: Option<String>,
    pub navigation_error: Option<&'static str>,
    pub last_error: Option<DiagnosticReport>,
    pub(crate) writes: VecDeque<Receiver<Receipt>>,
    pending_events: Arc<Mutex<NotebookWriteQueue>>,
    next_cell: u64,
}

impl Default for NotebookWorkspace {
    fn default() -> Self {
        let mut workspace = Self {
            ctx: Context::default(),
            id: NotebookId::new(),
            title: "Untitled notebook".to_owned(),
            title_draft: "Untitled notebook".to_owned(),
            revision: NotebookRevision::INITIAL,
            human_profile_id: CommandProfileId::default(),
            agent_profile_id: CommandProfileId::default(),
            variables: ShellVariables::default(),
            saved_variables: Vec::new(),
            cells: Vec::new(),
            run_all: NotebookRunAll::default(),
            finished_runs: Default::default(),
            history_selected_revision: None,
            permissions_sort: NotebookPermissionsSort::default(),
            permissions_search: String::new(),
            permissions_write_only: false,
            permissions_filter: NotebookPermissionsFilter::default(),
            permission_change: None,
            permissions_cache: None,
            permissions_generation: 0,
            import: None,
            navigation_error: None,
            last_error: None,
            writes: Default::default(),
            pending_events: Default::default(),
            data_status: Default::default(),
            next_cell: 0,
        };
        workspace.add_cell(false);
        workspace
    }
}

impl NotebookWorkspace {
    pub fn remember_finished_run(&mut self) {
        if let Some(run) = self.run_all.run()
            && run.is_idle()
        {
            self.finished_runs
                .entry(run.id)
                .or_insert_with(|| self.run_all.status(self.id));
        }
    }
    pub fn session_status(&self) -> cloud_terrastodon_shell::NotebookSessionStatus {
        let mut status = self.run_all.status(self.id);
        // Shallow estimate. Never serialize a value or walk a stream to paint the inventory.
        status.retained_shell_memory = Some(
            self.variables
                .iter()
                .map(|(name, output)| {
                    let base = name.len() + std::mem::size_of_val(output);
                    let data = cloud_terrastodon_shell::stream_len(output)
                        .map(|n| n.saturating_mul(std::mem::size_of::<usize>()))
                        .or_else(|| output.peek_facet()?.get::<String>().ok().map(String::len))
                        .unwrap_or_default();
                    base.saturating_add(data) as u64
                })
                .sum(),
        );
        status
    }
    /// Materialize an interactive GUI workspace from a persisted [`NotebookSnapshot`].
    pub fn from_snapshot(ctx: &Context, snapshot: NotebookSnapshot) -> Self {
        let mut workspace = Self {
            ctx: ctx.clone(),
            id: snapshot.id,
            title_draft: snapshot.title.clone(),
            title: snapshot.title,
            saved_variables: snapshot.saved_variables,
            revision: snapshot.revision,
            human_profile_id: snapshot.human_profile_id,
            agent_profile_id: snapshot.agent_profile_id,
            variables: ShellVariables::default(),
            cells: Vec::with_capacity(snapshot.cells.len()),
            run_all: NotebookRunAll::default(),
            finished_runs: Default::default(),
            history_selected_revision: None,
            permissions_sort: NotebookPermissionsSort::default(),
            permissions_search: String::new(),
            permissions_write_only: false,
            permissions_filter: NotebookPermissionsFilter::default(),
            permission_change: None,
            permissions_cache: None,
            permissions_generation: 0,
            import: None,
            navigation_error: None,
            last_error: None,
            writes: Default::default(),
            pending_events: Default::default(),
            data_status: Default::default(),
            next_cell: 0,
        };
        for state in &snapshot.cells {
            workspace.next_cell += 1;
            workspace
                .cells
                .push(NotebookCell::from_state(workspace.next_cell, state));
        }
        workspace
    }

    /// Apply a freshly materialized [`NotebookSnapshot`] while preserving live cell UI state
    /// for cells whose `(cell_uuid, source)` stayed intact.
    pub fn apply_snapshot(&mut self, snapshot: NotebookSnapshot) {
        if self.title_draft == self.title {
            self.title_draft = snapshot.title.clone();
        }
        self.saved_variables = snapshot.saved_variables;
        self.title = snapshot.title;
        self.revision = snapshot.revision;
        self.human_profile_id = snapshot.human_profile_id;
        self.agent_profile_id = snapshot.agent_profile_id;

        let mut existing_by_uuid: HashMap<NotebookCellId, NotebookCell> = self
            .cells
            .drain(..)
            .map(|cell| (cell.cell_uuid, cell))
            .collect();
        for state in &snapshot.cells {
            if let Some(mut cell) = existing_by_uuid.remove(&state.id) {
                cell.name = state.name.clone();
                cell.save_results = state.save_results;
                if cell.disclosure != state.disclosure {
                    self.variables.notebook_outputs.set_disclosure(
                        self.id,
                        state.id,
                        state.disclosure,
                    );
                    cell.disclosure = state.disclosure;
                }
                cell.last_execution_summary = state.last_execution.clone();
                if state.source != cell.synced_source {
                    if cell.source == cell.synced_source {
                        cell.source = state.source.clone();
                        cell.clear_result();
                        self.variables
                            .notebook_outputs
                            .clear_cell(self.id, cell.cell_uuid);
                    }
                    cell.synced_source = state.source.clone();
                }
                self.cells.push(cell);
            } else {
                self.next_cell += 1;
                self.cells
                    .push(NotebookCell::from_state(self.next_cell, state));
            }
        }
        for removed in existing_by_uuid.into_values() {
            self.run_all.remove_queued_cell(removed.cell_uuid);
            self.variables
                .notebook_outputs
                .clear_cell(self.id, removed.cell_uuid);
        }
    }

    pub fn rename(&mut self, store: &NotebookStore, title: String) -> bool {
        let trimmed = title.trim();
        if trimmed.is_empty() || trimmed == self.title {
            return false;
        }
        let next = trimmed.to_owned();
        if self.persist_event(
            store,
            NotebookEventKind::Renamed {
                title: next.clone(),
            },
        ) {
            self.title = next.clone();
            self.title_draft = next;
            true
        } else {
            false
        }
    }

    pub fn set_profile(&mut self, store: &NotebookStore, profile_id: CommandProfileId) -> bool {
        if self.human_profile_id == profile_id && self.agent_profile_id == profile_id {
            return false;
        }
        if !self.persist_event(
            store,
            NotebookEventKind::RuleProfileSelected {
                profile_id: profile_id.clone(),
            },
        ) {
            return false;
        }
        self.human_profile_id = profile_id.clone();
        self.agent_profile_id = profile_id;
        true
    }

    pub fn add_cell(&mut self, markdown: bool) -> u64 {
        self.insert_cell(self.cells.len(), markdown)
    }

    pub fn add_cell_persisted(&mut self, store: &NotebookStore, markdown: bool) -> u64 {
        self.insert_cell_persisted(store, self.cells.len(), markdown)
    }

    pub fn insert_cell(&mut self, index: usize, markdown: bool) -> u64 {
        let cell = self.new_cell(markdown, String::new(), NotebookCellTrust::Trusted);
        let id = cell.id;
        let insert_at = index.min(self.cells.len());
        self.cells.insert(insert_at, cell);
        id
    }

    pub fn insert_cell_persisted(
        &mut self,
        store: &NotebookStore,
        index: usize,
        markdown: bool,
    ) -> u64 {
        let insert_at = index.min(self.cells.len());
        let cell = self.new_cell(markdown, String::new(), NotebookCellTrust::Trusted);
        let ui_id = cell.id;
        let cell_uuid = cell.cell_uuid;
        let kind = cell.kind();
        let disclosure = cell.disclosure;
        self.cells.insert(insert_at, cell);
        self.persist_event(
            store,
            NotebookEventKind::CellInserted {
                cell_id: cell_uuid,
                index: insert_at,
                kind,
                name: None,
                source: String::new(),
                disclosure,
            },
        );
        ui_id
    }

    /// Whether a cell can be removed without interrupting an active execution
    /// or pending approval. Idle, completed, failed, Markdown, and queued cells
    /// remain removable even while a batch run is in progress.
    pub fn can_remove_cell(&self, cell: &NotebookCell) -> bool {
        !self.run_all.is_cell_active(cell.cell_uuid) && !cell.has_task() && !cell.needs_response()
    }

    pub fn index_of_cell(&self, cell_id: NotebookCellId) -> Option<usize> {
        self.cells.iter().position(|cell| cell.cell_uuid == cell_id)
    }

    pub fn remove_cell_persisted(&mut self, store: &NotebookStore, index: usize) -> Option<u64> {
        let cell = self.cells.get(index)?;
        if !self.can_remove_cell(cell) {
            return None;
        }
        let removed = self.cells.remove(index);
        self.run_all.remove_queued_cell(removed.cell_uuid);
        self.variables
            .notebook_outputs
            .clear_cell(self.id, removed.cell_uuid);
        self.persist_event(
            store,
            NotebookEventKind::CellRemoved {
                cell_id: removed.cell_uuid,
            },
        );
        self.cells
            .get(index)
            .or_else(|| self.cells.last())
            .map(|cell| cell.id)
    }

    pub fn commit_cell_source(&mut self, store: &NotebookStore, index: usize) {
        let Some(cell) = self.cells.get_mut(index) else {
            return;
        };
        if cell.source == cell.synced_source {
            return;
        }
        let cell_id = cell.cell_uuid;
        let source = cell.source.clone();
        let name = cell.name.clone();
        cell.synced_source = source.clone();
        self.persist_event(
            store,
            NotebookEventKind::CellUpdated {
                cell_id,
                source,
                name,
            },
        );
    }

    pub fn record_cell_disclosure(
        &mut self,
        store: &NotebookStore,
        index: usize,
        disclosure: NotebookCellDisclosure,
    ) {
        let Some(cell) = self.cells.get_mut(index) else {
            return;
        };
        cell.disclosure = disclosure;
        let cell_id = cell.cell_uuid;
        self.variables
            .notebook_outputs
            .set_disclosure(self.id, cell_id, disclosure);
        self.persist_event(
            store,
            NotebookEventKind::CellDisclosureChanged {
                cell_id,
                disclosure,
            },
        );
    }

    pub fn record_cell_execution(
        &mut self,
        store: &NotebookStore,
        cell_id: NotebookCellId,
        summary: NotebookCellExecutionSummary,
    ) {
        let Some(cell) = self.cells.iter().find(|cell| cell.cell_uuid == cell_id) else {
            return;
        };
        let change = NotebookDataChange::cell(
            self.id,
            cell_id,
            &cell.source,
            &self.variables,
            &summary.assigned_variables,
        );
        self.enqueue(
            store,
            Some(NotebookEventKind::CellExecuted { cell_id, summary }),
            vec![change],
        );
    }

    pub fn next_cell_or_append_persisted(&mut self, store: &NotebookStore, index: usize) -> u64 {
        match self.cells.get(index + 1) {
            Some(cell) => cell.id,
            None => self.add_cell_persisted(store, false),
        }
    }

    #[cfg(test)]
    pub fn append_notebook(&mut self, cells: Vec<ShellNotebookCell>) {
        for cell in cells {
            let cell = match cell {
                ShellNotebookCell::Code(source) => {
                    self.new_cell(false, source, NotebookCellTrust::UntrustedImported)
                }
                ShellNotebookCell::Markdown(source) => {
                    self.new_cell(true, source, NotebookCellTrust::Trusted)
                }
            };
            self.cells.push(cell);
        }
    }

    pub fn append_notebook_persisted(
        &mut self,
        store: &NotebookStore,
        cells: Vec<ShellNotebookCell>,
    ) {
        self.insert_sources(store, self.cells.len(), cells);
    }

    /// Paste source only. Copies have fresh identities, private disclosure and
    /// no inherited approvals, results or automatic launches.
    pub(crate) fn insert_sources(
        &mut self,
        store: &NotebookStore,
        start: usize,
        cells: Vec<ShellNotebookCell>,
    ) {
        let start = start.min(self.cells.len());
        for (offset, cell) in cells.into_iter().enumerate() {
            let index = start + offset;
            let (kind, cell) = match cell {
                ShellNotebookCell::Code(source) => (
                    NotebookCellKind::Code,
                    self.new_cell(false, source, NotebookCellTrust::UntrustedImported),
                ),
                ShellNotebookCell::Markdown(source) => (
                    NotebookCellKind::Markdown,
                    self.new_cell(true, source, NotebookCellTrust::Trusted),
                ),
            };
            let cell_uuid = cell.cell_uuid;
            let source = cell.source.clone();
            let disclosure = cell.disclosure;
            self.cells.insert(index, cell);
            self.persist_event(
                store,
                NotebookEventKind::CellInserted {
                    cell_id: cell_uuid,
                    index,
                    kind,
                    name: None,
                    source,
                    disclosure,
                },
            );
        }
    }

    /// Move each selected run one step, preserving its order and all live cell state.
    pub(crate) fn move_cells(
        &mut self,
        store: &NotebookStore,
        selected: &HashSet<NotebookCellId>,
        down: bool,
    ) -> bool {
        if self.run_all.running() {
            return false;
        }
        let mut changed = false;
        let count = self.cells.len();
        for offset in 1..count {
            let from = if down { count - 1 - offset } else { offset };
            let to_index = if down { from + 1 } else { from - 1 };
            let cell_id = self.cells[from].cell_uuid;
            if selected.contains(&cell_id) && !selected.contains(&self.cells[to_index].cell_uuid) {
                self.cells.swap(from, to_index);
                self.persist_event(store, NotebookEventKind::CellMoved { cell_id, to_index });
                changed = true;
            }
        }
        changed
    }

    /// Collect a selection at a gap in the original document. Move toward the
    /// gap from each side so untouched cells and selections retain their order.
    pub(crate) fn move_cells_to(
        &mut self,
        store: &NotebookStore,
        selected: &HashSet<NotebookCellId>,
        gap: usize,
    ) -> bool {
        if self.run_all.running() || gap > self.cells.len() {
            return false;
        }
        let chosen = |i: &usize| selected.contains(&self.cells[*i].cell_uuid);
        let above = (0..gap).rev().filter(chosen).zip((0..gap).rev());
        let below = (gap..self.cells.len()).filter(chosen).zip(gap..);
        let moves = above
            .chain(below)
            .filter(|(from, to)| from != to)
            .collect::<Vec<_>>();
        for &(from, to_index) in &moves {
            let cell = self.cells.remove(from);
            let cell_id = cell.cell_uuid;
            self.cells.insert(to_index, cell);
            self.persist_event(store, NotebookEventKind::CellMoved { cell_id, to_index });
        }
        !moves.is_empty()
    }

    /// Trust the current code without scheduling any cells to run.
    pub fn trust_all_cells(&mut self) {
        for cell in self.cells.iter_mut().filter(|cell| cell.needs_review()) {
            cell.trust();
        }
    }

    pub fn set_results_expanded(&mut self, expanded: bool) {
        for cell in &mut self.cells {
            cell.set_result_expanded(expanded);
        }
    }

    pub fn notebook(&self) -> Vec<ShellNotebookCell> {
        self.cells
            .iter()
            .map(|cell| {
                if cell.markdown {
                    ShellNotebookCell::Markdown(cell.source.clone())
                } else {
                    ShellNotebookCell::Code(cell.source.clone())
                }
            })
            .collect()
    }

    fn persist_event(&mut self, store: &NotebookStore, kind: NotebookEventKind) -> bool {
        self.enqueue(store, Some(kind), Vec::new())
    }

    pub fn save_cells(
        &mut self,
        store: &NotebookStore,
        ids: &HashSet<NotebookCellId>,
        enabled: bool,
    ) {
        let mut changes = Vec::new();
        let mut cells = Vec::new();
        for cell in &mut self.cells {
            if cell.markdown || !ids.contains(&cell.cell_uuid) || cell.save_results == enabled {
                continue;
            }
            cell.save_results = enabled;
            cells.push(cell.cell_uuid);
            if enabled {
                let assigned = self
                    .variables
                    .writers
                    .iter()
                    .filter(|(_, id)| **id == cell.cell_uuid)
                    .map(|(n, _)| n.clone())
                    .collect::<Vec<_>>();
                changes.push(NotebookDataChange::cell(
                    self.id,
                    cell.cell_uuid,
                    &cell.source,
                    &self.variables,
                    &assigned,
                ));
            }
        }
        if !cells.is_empty() {
            self.enqueue(
                store,
                Some(NotebookEventKind::SaveResults { cells, enabled }),
                changes,
            );
        }
    }

    /// The live rename already succeeded. Apply the preference immediately so a
    /// second edit before the writer responds uses the new name.
    pub(crate) fn record_variable_rename(&mut self, store: &NotebookStore, from: String, to: &str) {
        let to = to.trim();
        if from == to {
            return;
        }
        let Some(value) = self.variables.get(to).map(|v| Box::new(v.clone_value())) else {
            return;
        };
        let event = self.saved_variables.contains(&from).then(|| {
            self.saved_variables
                .retain(|name| name != &from && name != to);
            self.saved_variables.push(to.to_owned());
            NotebookEventKind::SavedVariableRenamed {
                from: from.clone(),
                to: to.to_owned(),
            }
        });
        self.enqueue(
            store,
            event,
            vec![NotebookDataChange::Rename {
                from,
                to: to.to_owned(),
                value,
            }],
        );
    }

    pub fn variable_controls(&mut self, ui: &mut Ui, store: &NotebookStore) {
        ui.menu_button("Saved variables", |ui| {
            ui.weak("Values are saved locally and may contain sensitive information.");
            let bytes = self.data_status.bytes;
            let size = match bytes {
                0..=1023 => format!("{bytes} B"),
                1024..=1_048_575 => format!("{:.1} KiB", bytes as f64 / 1024.0),
                _ => format!("{:.1} MiB", bytes as f64 / 1_048_576.0),
            };
            ui.weak(format!("{size} on disk"));
            let names = self
                .saved_variables
                .iter()
                .cloned()
                .chain(self.data_status.variables.iter().cloned())
                .chain(self.variables.iter().map(|(n, _)| n.to_owned()))
                .collect::<std::collections::BTreeSet<_>>();
            for name in names {
                let mut saved = self.saved_variables.contains(&name);
                ui.horizontal(|ui| {
                    if ui
                        .add(ShellCheckbox::new(
                            &mut saved,
                            format!("Save variable · {name}"),
                        ))
                        .changed()
                    {
                        self.saved_variables.retain(|n| n != &name);
                        if saved {
                            self.variables.promote_variable(&name);
                            self.saved_variables.push(name.clone());
                        }
                        let changes = if saved && self.variables.get(&name).is_some() {
                            vec![NotebookDataChange::variable(name.clone(), &self.variables)]
                        } else {
                            vec![]
                        };
                        self.enqueue(
                            store,
                            Some(NotebookEventKind::SaveVariable {
                                name: name.clone(),
                                enabled: saved,
                            }),
                            changes,
                        );
                    }
                    if !self.data_status.variables.contains(&name) {
                        ui.weak("No saved value");
                    }
                    if self.variables.writers.get(&name).is_some_and(|id| {
                        self.cells
                            .iter()
                            .any(|c| c.cell_uuid == *id && c.save_results)
                    }) {
                        ui.weak("Also saved by cell");
                    }
                    if ui
                        .add_enabled(
                            self.data_status.variables.contains(&name),
                            Button::new("Clear saved value").small(),
                        )
                        .clicked()
                    {
                        self.enqueue(
                            store,
                            None,
                            vec![NotebookDataChange::ClearVariable(name.clone())],
                        );
                    }
                });
            }
            if ui
                .add_enabled(
                    !self.data_status.is_empty(),
                    Button::new("Clear all saved notebook data"),
                )
                .clicked()
            {
                self.enqueue(store, None, vec![NotebookDataChange::Clear]);
                ui.close();
            }
        });
    }

    pub fn enqueue(
        &mut self,
        store: &NotebookStore,
        kind: Option<NotebookEventKind>,
        changes: Vec<NotebookDataChange>,
    ) -> bool {
        let observed = self.writes.is_empty().then_some(&self.data_status);
        let receipt = NotebookWriteQueue::enqueue(
            &self.pending_events,
            store,
            self.id,
            &self.ctx,
            observed,
            kind,
            changes,
        );
        self.writes.push_back(receipt);
        true
    }

    pub fn history_previews(&self) -> Arc<BTreeMap<NotebookRevision, String>> {
        let queue = self
            .pending_events
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        Arc::clone(&queue.previews)
    }

    /// Wait for the same ordered worker that handles normal frames. A failed
    /// edit must not stop later, already queued writes from reaching disk.
    pub(crate) fn flush_on_exit(&mut self, deadline: Instant) -> Result<()> {
        let mut first_failure = None;
        while let Some(rx) = self.writes.front() {
            let result = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(result) => result,
                Err(RecvTimeoutError::Disconnected) => Err(eyre::eyre!("Notebook writer stopped")),
                Err(RecvTimeoutError::Timeout) => {
                    eyre::bail!(
                        "Timed out waiting for {} notebook writes",
                        self.writes.len()
                    );
                }
            };
            self.writes.pop_front();
            if let Ok((_, _, Some(error))) | Err(error) = result {
                first_failure.get_or_insert(error);
            }
        }
        first_failure.map_or(Ok(()), Err)
    }

    pub(crate) fn poll_writes(&mut self) -> bool {
        let mut changed = false;
        while let Some(rx) = self.writes.front() {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => break,
                Err(_) => Err(eyre::eyre!("Notebook writer stopped")),
            };
            self.writes.pop_front();
            match result {
                Ok((snapshot, status, failure)) => {
                    changed = true;
                    if self.writes.is_empty() {
                        self.data_status = status;
                        self.apply_snapshot(snapshot);
                    }
                    if let Some(error) = failure {
                        self.last_error = Some(capture_gui_failure(
                            error,
                            "Could not persist notebook data",
                        ));
                    }
                }
                Err(error) => {
                    self.last_error = Some(capture_gui_failure(
                        error,
                        "Could not persist notebook event",
                    ))
                }
            }
        }
        changed
    }

    fn new_cell(
        &mut self,
        markdown: bool,
        source: String,
        trust: NotebookCellTrust,
    ) -> NotebookCell {
        self.next_cell += 1;
        NotebookCell::new(self.next_cell, markdown, source, trust)
    }
}
