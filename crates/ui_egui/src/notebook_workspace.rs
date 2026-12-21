use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use crate::notebook_cell::NotebookCell;
use crate::notebook_cell::NotebookCellTrust;
use crate::notebook_permissions_cache::NotebookPermissionsCache;
use crate::notebook_permissions_sort::NotebookPermissionsSort;
use crate::notebook_run_all::NotebookRunAll;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use cloud_terrastodon_shell::NotebookCellExecutionSummary;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookEventKind;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookRevision;
use cloud_terrastodon_shell::NotebookSnapshot;
use cloud_terrastodon_shell::NotebookStore;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_shell::ShellVariables;
use eframe::egui::Context;
use eyre::Result;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use teamy_tracing::DiagnosticReport;

type NotebookWrite = (
    NotebookEventKind,
    std::sync::mpsc::Sender<Result<NotebookSnapshot>>,
);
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
    pub permissions_granted_only: bool,
    pub permission_change: Option<std::sync::mpsc::Receiver<Result<()>>>,
    pub permissions_cache: Option<Arc<NotebookPermissionsCache>>,
    pub permissions_generation: u64,
    pub import: Option<String>,
    pub last_error: Option<DiagnosticReport>,
    pub(crate) writes:
        std::collections::VecDeque<std::sync::mpsc::Receiver<Result<NotebookSnapshot>>>,
    pending_events: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<NotebookWrite>>>,
    next_cell: u64,
    pending_focus: Option<(PortalTabId, u64)>,
}

impl Default for NotebookWorkspace {
    fn default() -> Self {
        let mut workspace = Self {
            ctx: Context::default(),
            id: NotebookId::new(),
            title: "Untitled notebook".to_owned(),
            title_draft: "Untitled notebook".to_owned(),
            revision: NotebookRevision::INITIAL,
            human_profile_id: CommandProfileId::built_in_strict_ask(),
            agent_profile_id: CommandProfileId::built_in_read_only_core(),
            variables: ShellVariables::default(),
            cells: Vec::new(),
            run_all: NotebookRunAll::default(),
            finished_runs: Default::default(),
            history_selected_revision: None,
            permissions_sort: NotebookPermissionsSort::default(),
            permissions_search: String::new(),
            permissions_write_only: false,
            permissions_granted_only: false,
            permission_change: None,
            permissions_cache: None,
            permissions_generation: 0,
            import: None,
            last_error: None,
            writes: Default::default(),
            pending_events: Default::default(),
            next_cell: 0,
            pending_focus: None,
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
            permissions_granted_only: false,
            permission_change: None,
            permissions_cache: None,
            permissions_generation: 0,
            import: None,
            last_error: None,
            writes: Default::default(),
            pending_events: Default::default(),
            next_cell: 0,
            pending_focus: None,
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
            self.variables
                .notebook_outputs
                .clear_cell(self.id, removed.cell_uuid);
        }
    }

    pub fn resolved_human_profile(&self) -> Result<CommandProfile> {
        CommandProfile::resolve_built_in(&self.human_profile_id)?
            .ok_or_else(|| eyre::eyre!("Unknown human profile {}", self.human_profile_id))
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

    pub fn set_profile(
        &mut self,
        store: &NotebookStore,
        principal: ExecutionOrigin,
        profile_id: CommandProfileId,
    ) -> bool {
        let unchanged = match principal {
            ExecutionOrigin::User => self.human_profile_id == profile_id,
            ExecutionOrigin::Agent => self.agent_profile_id == profile_id,
        };
        if unchanged {
            return false;
        }
        if self.persist_event(
            store,
            NotebookEventKind::ProfileChanged {
                principal,
                profile_id: profile_id.clone(),
            },
        ) {
            match principal {
                ExecutionOrigin::User => self.human_profile_id = profile_id,
                ExecutionOrigin::Agent => self.agent_profile_id = profile_id,
            }
            true
        } else {
            false
        }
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

    pub fn remove_cell_persisted(&mut self, store: &NotebookStore, index: usize) -> Option<u64> {
        if index >= self.cells.len() {
            return None;
        }
        let removed = self.cells.remove(index);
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
        index: usize,
        summary: NotebookCellExecutionSummary,
    ) {
        let Some(cell) = self.cells.get(index) else {
            return;
        };
        let cell_id = cell.cell_uuid;
        self.persist_event(store, NotebookEventKind::CellExecuted { cell_id, summary });
    }

    pub fn next_cell_or_append_persisted(&mut self, store: &NotebookStore, index: usize) -> u64 {
        match self.cells.get(index + 1) {
            Some(cell) => cell.id,
            None => self.add_cell_persisted(store, false),
        }
    }

    /// Run a cell for a temporary name generated by the variable store.
    #[expect(
        clippy::too_many_arguments,
        reason = "Variable cell execution uses the optional store alongside explicit UI and executor handles"
    )]
    pub fn run_variable_cell(
        &mut self,
        store: Option<&NotebookStore>,
        name: &str,
        tab: PortalTabId,
        ctx: &Context,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
    ) {
        let source = format!("var show {name}");
        let (index, inserted) = if let [cell] = self.cells.as_mut_slice()
            && !cell.markdown
            && !cell.needs_review()
            && cell.source.is_empty()
        {
            cell.source = source.clone();
            cell.synced_source = source.clone();
            (0, false)
        } else {
            let index = self.cells.len();
            let cell = self.new_cell(false, source.clone(), NotebookCellTrust::Trusted);
            self.cells.push(cell);
            (index, true)
        };
        if let Some(store) = store {
            let cell_uuid = self.cells[index].cell_uuid;
            let disclosure = self.cells[index].disclosure;
            if inserted {
                self.persist_event(
                    store,
                    NotebookEventKind::CellInserted {
                        cell_id: cell_uuid,
                        index,
                        kind: NotebookCellKind::Code,
                        name: None,
                        source,
                        disclosure,
                    },
                );
            } else {
                self.persist_event(
                    store,
                    NotebookEventKind::CellUpdated {
                        cell_id: cell_uuid,
                        source,
                        name: None,
                    },
                );
            }
        }
        let cell = &mut self.cells[index];
        if let Err(error) = cell.start(ctx, &self.variables, executor, cache, tracker) {
            cell.error = Some(capture_gui_failure(error, "Shell cell could not start"));
        }
        self.pending_focus = Some((tab, cell.id));
        ctx.request_repaint();
    }

    pub fn take_cell_focus(&mut self, tab: PortalTabId) -> Option<u64> {
        self.pending_focus
            .take_if(|(target, _)| *target == tab)
            .map(|(_, cell)| cell)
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
        let (tx, rx) = std::sync::mpsc::channel();
        self.writes.push_back(rx);
        let queue = self.pending_events.clone();
        let mut pending = queue.lock().unwrap_or_else(|e| e.into_inner());
        pending.push_back((kind, tx));
        if pending.len() > 1 {
            return true;
        }
        drop(pending);
        let id = self.id;
        let store = store.clone();
        let ctx = self.ctx.clone();
        tokio::task::spawn_blocking(move || {
            loop {
                // Keep the head queued until the append finishes. Only the first
                // producer for an empty queue starts a writer.
                let Some((kind, tx)) = queue
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .front()
                    .cloned()
                else {
                    break;
                };
                let result = store
                    .append_event(id, ExecutionOrigin::User, kind)
                    .and_then(|_| store.snapshot(id, None));
                let _ = tx.send(result);
                ctx.request_repaint();
                let mut pending = queue.lock().unwrap_or_else(|e| e.into_inner());
                pending.pop_front();
                if pending.is_empty() {
                    break;
                }
            }
        });
        true
    }

    pub(crate) fn poll_writes(&mut self) -> bool {
        let mut changed = false;
        while let Some(rx) = self.writes.front() {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => Err(eyre::eyre!("Notebook writer stopped")),
            };
            self.writes.pop_front();
            match result {
                Ok(snapshot) => {
                    changed = true;
                    if self.writes.is_empty() {
                        self.apply_snapshot(snapshot);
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
