use crate::app::MyApp;
use crate::capture_gui_failure::capture_gui_failure;
use crate::notebook_view::NotebookView;
use crate::notebook_workspace::NotebookWorkspace;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookEventKind;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookRevision;
use cloud_terrastodon_shell::NotebookStore;
use cloud_terrastodon_shell::NotebookSummary;
use cloud_terrastodon_shell::ShellNotebookCell;
use eframe::egui::Button;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use std::collections::HashMap;
use teamy_tracing::DiagnosticReport;

/// Multi-notebook manager owned by one GUI window, backed by [`NotebookStore`].
pub(crate) struct NotebookRegistry {
    store: NotebookStore,
    pub summaries: Vec<NotebookSummary>,
    summaries_loaded: bool,
    pub open: HashMap<NotebookId, NotebookWorkspace>,
    pub active_variable_notebook: Option<NotebookId>,
    pub new_title_draft: String,
    pub error: Option<DiagnosticReport>,
}

impl Default for NotebookRegistry {
    fn default() -> Self {
        Self::with_store(NotebookStore::app_home())
    }
}

impl NotebookRegistry {
    pub fn for_demo_account(account_id: CloudTerrastodonAccountId) -> Self {
        Self::with_store(NotebookStore::for_demo_scope(Some(account_id)))
    }

    pub fn with_store(store: NotebookStore) -> Self {
        Self {
            store,
            summaries: Vec::new(),
            summaries_loaded: false,
            open: HashMap::new(),
            active_variable_notebook: None,
            new_title_draft: String::new(),
            error: None,
        }
    }

    pub fn store(&self) -> &NotebookStore {
        &self.store
    }

    pub fn ensure_summaries_loaded(&mut self) {
        if !self.summaries_loaded {
            self.refresh_summaries();
        }
    }

    pub fn refresh_summaries(&mut self) {
        match self.store.list() {
            Ok(summaries) => {
                self.summaries = summaries;
                self.summaries_loaded = true;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(capture_gui_failure(error, "Could not list notebooks"));
            }
        }
    }

    /// Create a new persisted Notebook seeded with one empty shell cell.
    pub fn create_notebook(&mut self, title: impl Into<String>) -> Result<NotebookId> {
        let title = title.into();
        let trimmed = title.trim();
        let title = if trimmed.is_empty() {
            format!("Notebook {}", self.summaries.len() + 1)
        } else {
            trimmed.to_owned()
        };
        let created = self.store.create(title, ExecutionOrigin::User)?;
        self.store.append_event(
            created.id,
            ExecutionOrigin::User,
            NotebookEventKind::CellInserted {
                cell_id: NotebookCellId::new(),
                index: 0,
                kind: NotebookCellKind::Code,
                name: None,
                source: String::new(),
                disclosure: NotebookCellDisclosure::Private,
            },
        )?;
        let snapshot = self.store.snapshot(created.id, None)?;
        let id = snapshot.id;
        self.open
            .insert(id, NotebookWorkspace::from_snapshot(snapshot));
        self.active_variable_notebook = Some(id);
        self.refresh_summaries();
        Ok(id)
    }

    /// Create a new persisted Notebook seeded from a template of [`ShellNotebookCell`]s.
    pub fn create_from_template(
        &mut self,
        title: impl Into<String>,
        cells: Vec<ShellNotebookCell>,
    ) -> Result<NotebookId> {
        let created = self.store.create(title, ExecutionOrigin::User)?;
        let mut workspace = NotebookWorkspace::from_snapshot(created);
        workspace.append_notebook_persisted(&self.store, cells);
        let id = workspace.id;
        self.open.insert(id, workspace);
        self.active_variable_notebook = Some(id);
        self.refresh_summaries();
        Ok(id)
    }

    /// Fork `source_id` at `revision` (or latest) into a new independent persisted Notebook.
    pub fn fork_notebook(
        &mut self,
        source_id: NotebookId,
        revision: Option<NotebookRevision>,
        new_title: impl Into<String>,
    ) -> Result<NotebookId> {
        let forked = self
            .store
            .fork(source_id, revision, new_title, ExecutionOrigin::User)?;
        let id = forked.id;
        self.open
            .insert(id, NotebookWorkspace::from_snapshot(forked));
        self.refresh_summaries();
        Ok(id)
    }

    /// Return the open workspace for `id`, loading from [`NotebookStore`] on first access
    /// and reconciling any external/Agent revisions persisted since the last render.
    pub fn open_or_load(&mut self, id: NotebookId) -> Option<&mut NotebookWorkspace> {
        if !self.open.contains_key(&id) {
            match self.store.snapshot(id, None) {
                Ok(snapshot) => {
                    self.open
                        .insert(id, NotebookWorkspace::from_snapshot(snapshot));
                    self.error = None;
                }
                Err(error) => {
                    self.error = Some(capture_gui_failure(error, "Could not open notebook"));
                    return None;
                }
            }
        }
        let store = &self.store;
        let workspace = self.open.get_mut(&id)?;
        workspace.sync_from_store(store);
        self.active_variable_notebook = Some(id);
        Some(workspace)
    }

    /// Synchronize an already-open notebook with external edits on disk and refresh list metadata.
    pub fn sync_notebook(&mut self, id: NotebookId) {
        if let Some(workspace) = self.open.get_mut(&id) {
            workspace.sync_from_store(&self.store);
        }
        self.refresh_summaries();
    }

    /// Resolve the display title of `id` for browser tabs and breadcrumbs.
    pub fn title_for(&self, id: NotebookId) -> Option<&str> {
        self.open
            .get(&id)
            .map(|workspace| workspace.title.as_str())
            .or_else(|| {
                self.summaries
                    .iter()
                    .find(|summary| summary.id == id)
                    .map(|summary| summary.title.as_str())
            })
    }

    /// Pick the target Notebook for `"Store as variable"` actions from portal views,
    /// creating a `"Scratchpad"` notebook on demand when none exists yet.
    fn ensure_variable_notebook(&mut self) -> Option<NotebookId> {
        if let Some(id) = self.active_variable_notebook
            && self.open_or_load(id).is_some()
        {
            return Some(id);
        }
        self.ensure_summaries_loaded();
        if let Some(summary) = self.summaries.first() {
            let id = summary.id;
            if self.open_or_load(id).is_some() {
                return Some(id);
            }
        }
        match self.create_notebook("Scratchpad") {
            Ok(id) => Some(id),
            Err(error) => {
                self.error = Some(capture_gui_failure(
                    error,
                    "Could not create scratchpad notebook",
                ));
                None
            }
        }
    }

    /// Capture the current view's value on demand and offer to inspect it in a Notebook.
    pub fn show_store_variable(
        &mut self,
        ui: &mut Ui,
        id: Id,
        button: Button<'_>,
        description: &'static str,
        capture: Option<impl FnOnce() -> CliOutput>,
    ) -> Option<(PortalTabOpen, NotebookId, String)> {
        let mut stored = ui.data(|data| data.get_temp::<(NotebookId, String)>(id));
        if ui
            .add_enabled(capture.is_some(), button)
            .on_hover_text(description)
            .clicked()
            && let Some(capture) = capture
            && let Some(notebook_id) = self.ensure_variable_notebook()
            && let Some(workspace) = self.open.get_mut(&notebook_id)
        {
            let name = workspace.variables.store(capture());
            ui.data_mut(|data| data.insert_temp(id, (notebook_id, name.clone())));
            stored = Some((notebook_id, name));
        }
        let (notebook_id, name) = stored.filter(|(notebook_id, name)| {
            self.open
                .get(notebook_id)
                .is_some_and(|workspace| workspace.variables.get(name).is_some())
        })?;
        ui.monospace(&name);
        let response = ui.link("Open notebook");
        let open = PortalTabOpen::from_response(&response, || {
            NotebookView::Editor.target(notebook_id)
        })?;
        Some((open, notebook_id, name))
    }
}

impl MyApp {
    pub(crate) fn open_notebook_variable(
        &mut self,
        open: PortalTabOpen,
        notebook_id: NotebookId,
        name: String,
        context: &Context,
    ) {
        let context = context.clone();
        open.open_with(self, move |app, tab| {
            let store = app.notebooks.store().clone();
            if let Some(workspace) = app.notebooks.open_or_load(notebook_id) {
                workspace.run_variable_cell(
                    Some(&store),
                    &name,
                    tab,
                    &context,
                    &app.executor,
                    &app.work_cache,
                    &app.work_tracker,
                );
            }
            app.notebooks.refresh_summaries();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::NotebookRegistry;
    use crate::notebook_ui::GROUP_ACCESS_REVIEW_NOTEBOOK;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_shell::NotebookCellDisclosure;
    use cloud_terrastodon_shell::NotebookCellId;
    use cloud_terrastodon_shell::NotebookCellKind;
    use cloud_terrastodon_shell::NotebookEventKind;
    use cloud_terrastodon_shell::NotebookId;
    use cloud_terrastodon_shell::NotebookRevision;
    use cloud_terrastodon_shell::NotebookSnapshot;
    use cloud_terrastodon_shell::NotebookStore;
    use cloud_terrastodon_shell::ShellNotebookCell;
    use eyre::Result;
    use std::fs;

    #[test]
    fn multi_notebook_registry_creates_templates_syncs_agent_edits_and_scrubs_history()
    -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "cloud-terrastodon-notebook-registry-test-{}",
            NotebookId::new()
        ));
        let store = NotebookStore::new(dir.join("notebooks"));
        let mut registry = NotebookRegistry::with_store(store.clone());

        let first_id = registry.create_notebook("Incident Triage")?;
        let template_cells: Vec<ShellNotebookCell> =
            facet_json::from_str(GROUP_ACCESS_REVIEW_NOTEBOOK)?;
        let template_count = template_cells.len();
        let review_id = registry.create_from_template("Group access review", template_cells)?;

        assert_eq!(registry.summaries.len(), 2);
        assert_eq!(registry.title_for(first_id), Some("Incident Triage"));
        assert_eq!(registry.title_for(review_id), Some("Group access review"));
        assert_eq!(
            registry.open_or_load(review_id).map(|ws| ws.cells.len()),
            Some(template_count)
        );

        // Toggle cell 0 disclosure to SharedWithAgent and verify persistence.
        {
            let ws = registry.open_or_load(first_id).unwrap();
            assert_eq!(ws.cells.len(), 1);
            assert_eq!(ws.cells[0].disclosure, NotebookCellDisclosure::Private);
            ws.cells[0].source = "echo baseline".to_owned();
            ws.commit_cell_source(&store, 0);
            ws.record_cell_disclosure(&store, 0, NotebookCellDisclosure::SharedWithAgent);
        }
        let rev_before_agent = registry.open_or_load(first_id).unwrap().revision;

        // Simulate the paired Agent curating a new Markdown cell into the same Notebook on disk.
        let agent_cell_id = NotebookCellId::new();
        store.append_event(
            first_id,
            ExecutionOrigin::Agent,
            NotebookEventKind::CellInserted {
                cell_id: agent_cell_id,
                index: 1,
                kind: NotebookCellKind::Markdown,
                name: Some("summary".parse()?),
                source: "## Findings\nBaseline verified.".to_owned(),
                disclosure: NotebookCellDisclosure::SharedWithAgent,
            },
        )?;

        // Opening/syncing pulls the Agent's new cell into the live workspace without losing cell 0.
        {
            let ws = registry.open_or_load(first_id).unwrap();
            assert!(ws.revision > rev_before_agent);
            assert_eq!(ws.cells.len(), 2);
            assert_eq!(ws.cells[0].source, "echo baseline");
            assert_eq!(
                ws.cells[0].disclosure,
                NotebookCellDisclosure::SharedWithAgent
            );
            assert_eq!(ws.cells[1].cell_uuid, agent_cell_id);
            assert!(ws.cells[1].markdown);
        }

        // Historical timeline scrubbing replays earlier revisions without mutating the NDJSON log.
        let events_before_scrub = store.load_events(first_id)?;
        let r1 = NotebookSnapshot::replay(
            first_id,
            &events_before_scrub,
            Some(NotebookRevision::new(1)),
        )?;
        assert_eq!(r1.cells.len(), 1);
        assert_eq!(r1.cells[0].source, "");
        assert_eq!(
            store.load_events(first_id)?.len(),
            events_before_scrub.len()
        );

        // Non-destructive Restore appends a RevisionRestored event while keeping all prior history.
        {
            let ws = registry.open_or_load(first_id).unwrap();
            ws.restore_revision(&store, rev_before_agent)?;
            assert_eq!(ws.cells.len(), 1);
            assert_eq!(ws.cells[0].source, "echo baseline");
        }
        assert_eq!(
            store.load_events(first_id)?.len(),
            events_before_scrub.len() + 1
        );

        // Forking at the Agent-curated revision produces an independent 3rd Notebook.
        let agent_rev = NotebookRevision::new(rev_before_agent.as_u64() + 1);
        let forked_id = registry.fork_notebook(first_id, Some(agent_rev), "Triage Fork")?;
        assert_ne!(forked_id, first_id);
        assert_eq!(registry.summaries.len(), 3);
        let forked = registry.open_or_load(forked_id).unwrap();
        assert_eq!(forked.cells.len(), 2);
        assert_eq!(forked.cells[1].source, "## Findings\nBaseline verified.");
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
