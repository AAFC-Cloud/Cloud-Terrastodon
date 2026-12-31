use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::capture_gui_failure::capture_gui_failure;
use crate::journal_inventory::JournalInventory;
use crate::notebook_view::NotebookView;
use crate::notebook_workspace::NotebookWorkspace;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookDataStatus;
use cloud_terrastodon_shell::NotebookEventKind;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookSnapshot;
use cloud_terrastodon_shell::NotebookStore;
use cloud_terrastodon_shell::NotebookSummary;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_shell::ShellVariables;
use eframe::egui::Button;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;
use std::time::SystemTime;
use teamy_tracing::DiagnosticReport;

type PendingVariable = (Id, Receiver<Result<(NotebookSnapshot, CliOutput)>>);
// The metadata cache outlives the initial handoff. Move restored values into
// the workspace so clearing a result also releases its backing allocation.
type LoadedNotebook = (
    ((u64, SystemTime), Option<(u64, SystemTime)>),
    NotebookSnapshot,
    Mutex<Option<ShellVariables>>,
    Option<NotebookDataStatus>,
);

/// Multi-notebook manager owned by one GUI window, backed by [`NotebookStore`].
pub(crate) struct NotebookRegistry {
    store: NotebookStore,
    pub summaries: Vec<NotebookSummary>,
    pub inventory: JournalInventory<NotebookId>,
    summaries_loaded: bool,
    listing: Option<Receiver<Result<Vec<NotebookSummary>>>>,
    pub(crate) creating: Option<Receiver<Result<NotebookSnapshot>>>,
    pub(crate) generation: u64,
    pub open: HashMap<NotebookId, NotebookWorkspace>,
    pub active_variable_notebook: Option<NotebookId>,
    storing_variable: Option<PendingVariable>,
    /// Source-only clipboard shared between the notebook panes in this window.
    pub cell_clipboard: Option<String>,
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
            inventory: JournalInventory::default(),
            summaries_loaded: false,
            listing: None,
            creating: None,
            generation: 0,
            open: HashMap::new(),
            active_variable_notebook: None,
            storing_variable: None,
            cell_clipboard: None,
            new_title_draft: String::new(),
            error: None,
        }
    }

    pub fn store(&self) -> &NotebookStore {
        &self.store
    }

    pub fn poll_deletions(&mut self, ctx: &Context, tabs: &mut PortalTabs) {
        let Some(deleted) = self.inventory.poll() else {
            return;
        };
        self.listing = None;
        self.summaries.retain(|item| !deleted.contains(&item.id));
        self.refresh_summaries();
        tabs.redirect_deleted(
            |target| matches!(target, PortalTabTarget::Notebook { id, .. } if deleted.contains(id)),
        );
        for id in deleted {
            self.open.remove(&id);
            if self.active_variable_notebook == Some(id) {
                self.active_variable_notebook = None;
            }
            let key = Id::new(("notebook", self.store.notebook_path(id)));
            crate::background_load::forget::<LoadedNotebook>(ctx, key);
        }
    }

    pub fn refresh_summaries(&mut self) {
        self.summaries_loaded = false;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn loading_summaries(&self) -> bool {
        self.listing.is_some() && self.summaries.is_empty()
    }

    pub fn ensure_summaries_loaded(&mut self, ui: &Ui) {
        if let Some(result) = receive(&mut self.listing) {
            match result {
                Ok(rows) => {
                    self.summaries = rows;
                    self.error = None;
                }
                Err(error) => {
                    self.error = Some(capture_gui_failure(error, "Could not list notebooks"))
                }
            }
        }
        if !self.summaries_loaded && self.listing.is_none() {
            self.summaries_loaded = true;
            let store = self.store.clone();
            self.listing = Some(launch(ui, move || store.list()));
        }
    }

    pub fn create(
        store: &NotebookStore,
        title: String,
        cells: Vec<ShellNotebookCell>,
    ) -> Result<NotebookSnapshot> {
        Self::create_in_profile(store, title, cells, CommandProfileId::default())
    }

    pub fn create_in_profile(
        store: &NotebookStore,
        title: String,
        cells: Vec<ShellNotebookCell>,
        profile: CommandProfileId,
    ) -> Result<NotebookSnapshot> {
        let id = store
            .create_with_profile(NotebookId::new(), title, ExecutionOrigin::User, profile)?
            .id;
        for (index, cell) in cells.into_iter().enumerate() {
            let (kind, source) = match cell {
                ShellNotebookCell::Code(s) => (NotebookCellKind::Code, s),
                ShellNotebookCell::Markdown(s) => (NotebookCellKind::Markdown, s),
            };
            store.append_event(
                id,
                ExecutionOrigin::User,
                NotebookEventKind::CellInserted {
                    cell_id: NotebookCellId::new(),
                    index,
                    kind,
                    name: None,
                    source,
                    disclosure: NotebookCellDisclosure::Private,
                },
            )?;
        }
        store.snapshot(id, None)
    }

    pub fn start(
        &mut self,
        ui: &Ui,
        job: impl FnOnce(NotebookStore) -> Result<NotebookSnapshot> + Send + 'static,
    ) {
        let store = self.store.clone();
        self.creating = Some(launch(ui, move || job(store)));
    }

    pub fn completed(&mut self, ui: &mut Ui) -> Option<NotebookId> {
        if let Some(result) = receive(&mut self.creating) {
            match result {
                Ok(snapshot) => {
                    let id = snapshot.id;
                    self.accept(ui.ctx(), snapshot);
                    self.refresh_summaries();
                    self.active_variable_notebook = Some(id);
                    return Some(id);
                }
                Err(e) => self.error = Some(capture_gui_failure(e, "Notebook operation failed")),
            }
        }
        if self.creating.is_some() {
            ui.spinner();
            ui.disable();
        }
        None
    }

    pub fn accept(&mut self, ctx: &Context, snapshot: NotebookSnapshot) {
        if let Some(workspace) = self.open.get_mut(&snapshot.id) {
            if workspace.writes.is_empty() && snapshot.revision > workspace.revision {
                workspace.apply_snapshot(snapshot);
            }
        } else {
            self.open
                .insert(snapshot.id, NotebookWorkspace::from_snapshot(ctx, snapshot));
        }
    }

    pub fn refresh_open(&mut self, ui: &mut Ui, id: NotebookId) {
        let store = self.store.clone();
        let path = store.notebook_path(id);
        let key = Id::new(("notebook", &path));
        let interval = Duration::from_millis(750);
        // User input, focus changes and active runs already wake egui. Only
        // check the file on those frames, never on an idle repaint timer.
        let opening = !self.open.contains_key(&id);
        let result = crate::background_load::load::<LoadedNotebook>(
            ui,
            key,
            self.generation,
            interval,
            move |previous| {
                if !path.try_exists()? {
                    store.load_events(id)?;
                }
                let metadata = path.metadata()?;
                let data_stamp = match store.data_path(id).metadata() {
                    Ok(data) => Some((data.len(), data.modified()?)),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => return Err(error.into()),
                };
                let stamp = ((metadata.len(), metadata.modified()?), data_stamp);
                if let Some(previous) = &previous
                    && previous.0 == stamp
                {
                    return Ok(Arc::clone(previous));
                }
                let snapshot = store.snapshot(id, None)?;
                let (values, status) = if opening {
                    match store.restore_with_status(&snapshot) {
                        Ok((values, status)) => (Some(values), Some(status)),
                        Err(error) => {
                            let mut vars = ShellVariables::default();
                            vars.restore_errors
                                .push(format!("Could not restore notebook data: {error:#}"));
                            (Some(vars), None)
                        }
                    }
                } else if let Some(previous) = previous
                    && previous.0.1 == data_stamp
                {
                    (None, previous.3.clone())
                } else {
                    (None, Some(store.data_status(id)?))
                };
                Ok(Arc::new((stamp, snapshot, Mutex::new(values), status)))
            },
        );
        match result {
            Ok(Some(snapshot)) => {
                if self
                    .open
                    .get(&id)
                    .is_none_or(|ws| ws.revision < snapshot.1.revision)
                {
                    let fresh = !self.open.contains_key(&id);
                    self.accept(ui.ctx(), snapshot.1.clone());
                    if fresh
                        && let Some(values) =
                            snapshot.2.lock().unwrap_or_else(|e| e.into_inner()).take()
                        && let Some(ws) = self.open.get_mut(&id)
                    {
                        ws.variables = values;
                        for cell in &mut ws.cells {
                            cell.restore_result(id, &ws.variables);
                        }
                    }
                }
                if let Some(ws) = self.open.get_mut(&id)
                    && ws.writes.is_empty()
                    && let Some(status) = &snapshot.3
                    && status.generation > ws.data_status.generation
                {
                    ws.data_status = status.clone();
                }
                self.active_variable_notebook = Some(id);
            }
            Err(error) => self.error = Some(capture_gui_failure(error, "Could not open notebook")),
            _ => {}
        }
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

    // Poll independently of the originating tab so closing it never leaves
    // other Store buttons disabled or discards a completed capture.
    pub fn poll_stored_variable(&mut self, ctx: &Context) -> Option<(NotebookId, String)> {
        let Some((id, job)) = &self.storing_variable else {
            return None;
        };
        let result = match job.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(eyre::eyre!("Variable worker stopped")),
        };
        let id = *id;
        self.storing_variable = None;
        match result {
            Ok((snapshot, value)) => {
                let notebook_id = snapshot.id;
                self.accept(ctx, snapshot);
                self.active_variable_notebook = Some(notebook_id);
                self.refresh_summaries();
                if let Some(workspace) = self.open.get_mut(&notebook_id) {
                    let name = workspace.store_temporary(value);
                    ctx.data_mut(|data| data.insert_temp(id, (notebook_id, name.clone())));
                    return Some((notebook_id, name));
                }
            }
            Err(error) => {
                let message = format!("Could not store variable: {error:#}");
                ctx.data_mut(|data| data.insert_temp(id.with("store-error"), message));
            }
        }
        None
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
        let stored = ui.data(|data| data.get_temp::<(NotebookId, String)>(id));
        if ui
            .add_enabled(capture.is_some() && self.storing_variable.is_none(), button)
            .tooltip_above(description)
            .clicked()
            && let Some(capture) = capture
        {
            ui.data_mut(|data| data.remove::<String>(id.with("store-error")));
            let value = capture();
            if let Some(notebook_id) = self.active_variable_notebook
                && let Some(workspace) = self.open.get_mut(&notebook_id)
            {
                let name = workspace.store_temporary(value);
                ui.data_mut(|d| d.insert_temp(id, (notebook_id, name.clone())));
                return Some((
                    PortalTabOpen::Current(NotebookView::Variables.target(notebook_id)),
                    notebook_id,
                    name,
                ));
            } else {
                let store = self.store.clone();
                let job = launch(ui, move || {
                    let snapshot = if let Some(first) = store.list()?.first() {
                        store.snapshot(first.id, None)?
                    } else {
                        Self::create(
                            &store,
                            "Scratchpad".into(),
                            vec![ShellNotebookCell::Code(String::new())],
                        )?
                    };
                    Ok((snapshot, value))
                });
                self.storing_variable = Some((id, job));
            }
        }
        if let Some(error) = ui.data(|data| data.get_temp::<String>(id.with("store-error"))) {
            ui.colored_label(ui.visuals().error_fg_color, error);
            if ui.small_button("Dismiss").clicked() {
                ui.data_mut(|data| data.remove::<String>(id.with("store-error")));
            }
        }
        let (notebook_id, name) = stored.filter(|(notebook_id, name)| {
            self.open
                .get(notebook_id)
                .is_some_and(|workspace| workspace.variables.get(name).is_some())
        })?;
        ui.monospace(&name);
        let response = ui.link("Show in Variables");
        let open = PortalTabOpen::from_response(&response, || {
            NotebookView::Variables.target(notebook_id)
        })?;
        Some((open, notebook_id, name))
    }
}

impl NotebookWorkspace {
    pub(crate) fn store_temporary(&mut self, value: CliOutput) -> String {
        self.variables.store_avoiding(value, |name| {
            self.cells
                .iter()
                .filter_map(|cell| cell.solicitation.as_ref())
                .any(|input| input.waiting() && input.request.name == name)
        })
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
            app.notebooks.active_variable_notebook = Some(notebook_id);
            context.data_mut(|data| {
                data.insert_temp(Id::new(("reveal-variable", tab, notebook_id)), name)
            });
            context.request_repaint();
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
    use eframe::egui::Context;
    use eframe::egui::ViewportId;
    use eyre::Result;
    use std::fs;
    use std::time::Duration;

    async fn drain(workspace: &mut super::NotebookWorkspace) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !workspace.writes.is_empty() {
                workspace.poll_writes();
                tokio::task::yield_now().await;
            }
        })
        .await?;
        Ok(())
    }

    #[tokio::test]
    async fn notebook_persistence_renames_explicit_and_temporary_variables() -> Result<()> {
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_shell::NotebookDataChange;

        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let id = store.create("Rename", ExecutionOrigin::User)?.id;
        for name in ["first", "saved"] {
            store.append_event(
                id,
                ExecutionOrigin::User,
                NotebookEventKind::SaveVariable {
                    name: name.into(),
                    enabled: true,
                },
            )?;
        }
        let mut ws =
            super::NotebookWorkspace::from_snapshot(&Context::default(), store.snapshot(id, None)?);
        ws.variables.set("first", CliOutput::facet(41_u64))?;
        ws.variables.rename("first", "  saved  ")?;
        ws.record_variable_rename(&store, "first".into(), "  saved  ");
        assert_eq!(ws.saved_variables, ["saved"]);
        // Rename again before acknowledging the first queued write.
        ws.variables.rename("saved", "last")?;
        ws.record_variable_rename(&store, "saved".into(), "last");
        assert_eq!(ws.saved_variables, ["last"]);
        drain(&mut ws).await?;
        assert!(ws.last_error.is_none());
        assert_eq!(store.snapshot(id, None)?.saved_variables, ["last"]);
        assert!(ws.data_status.variables.contains("last"));
        let before_clear = ws.data_status.generation;
        let revision = ws.revision;
        ws.variables.remove("last");
        ws.enqueue(
            &store,
            None,
            vec![NotebookDataChange::ClearVariable("last".into())],
        );
        drain(&mut ws).await?;
        assert!(ws.data_status.is_empty());
        assert!(ws.data_status.generation > before_clear);
        assert_eq!(ws.data_status.bytes, store.data_path(id).metadata()?.len());
        assert_eq!(ws.saved_variables, ["last"]);

        let temporary = ws.variables.store(CliOutput::facet(42_u64));
        ws.variables.rename(&temporary, "last")?;
        ws.record_variable_rename(&store, temporary, "last");
        drain(&mut ws).await?;
        assert!(ws.last_error.is_none());
        assert_eq!(ws.revision, revision);
        assert!(ws.data_status.variables.contains("last"));
        assert_eq!(ws.data_status.bytes, store.data_path(id).metadata()?.len());
        let restored = store.restore_values(&store.snapshot(id, None)?)?;
        let value = restored.get("last").unwrap().peek_facet().unwrap();
        assert_eq!(*value.get::<u64>()?, 42);
        Ok(())
    }

    #[tokio::test]
    async fn notebook_persistence_reconciles_rejected_saves_and_keeps_previews_local() -> Result<()>
    {
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_shell::NotebookCellExecutionSummary;
        use cloud_terrastodon_shell::NotebookCellResult;
        use facet::Facet;
        use jiff::Timestamp;

        #[derive(Facet)]
        struct Unregistered {
            value: u64,
        }
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let snapshot = NotebookRegistry::create(
            &store,
            "Preview".into(),
            vec![ShellNotebookCell::Code("echo input".into())],
        )?;
        let id = snapshot.id;
        let cell = snapshot.cells[0].id;
        let revision = snapshot.revision;
        let mut ws = super::NotebookWorkspace::from_snapshot(&Context::default(), snapshot);
        ws.variables.notebook_outputs.record(
            id,
            cell,
            None,
            "echo input",
            NotebookCellResult::Success(CliOutput::facet(Unregistered { value: 1 })),
        );
        ws.save_cells(&store, &[cell].into_iter().collect(), true);
        assert!(ws.cells[0].save_results);
        drain(&mut ws).await?;
        assert!(ws.last_error.is_some());
        assert_eq!(ws.revision, revision);
        assert!(!ws.cells[0].save_results);
        assert!(!store.data_path(id).exists());

        ws.last_error = None;
        let text = "session-only-output";
        ws.variables.notebook_outputs.record(
            id,
            cell,
            None,
            "echo input",
            NotebookCellResult::Success(CliOutput::facet(text.to_owned())),
        );
        ws.record_cell_execution(
            &store,
            cell,
            NotebookCellExecutionSummary {
                executed_at: Timestamp::now(),
                actor: ExecutionOrigin::User,
                command: "echo input".into(),
                succeeded: true,
                output_shape: Some("String".into()),
                row_count: None,
                preview: Some(NotebookCellExecutionSummary::bounded_preview(text)),
                error_summary: None,
                assigned_variables: Vec::new(),
                referenced_variables: Vec::new(),
            },
        );
        drain(&mut ws).await?;
        assert!(ws.last_error.is_none());
        assert_eq!(ws.history_previews()[&ws.revision], text);
        assert!(!fs::read_to_string(store.notebook_path(id))?.contains(text));
        assert!(!store.data_path(id).exists());
        let reopened =
            super::NotebookWorkspace::from_snapshot(&Context::default(), store.snapshot(id, None)?);
        assert!(reopened.history_previews().is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn notebook_persistence_reopens_only_selected_outputs_and_bindings() -> Result<()> {
        use crate::reflected_value::tests::selected_entra_group_fixture;
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_shell::NotebookCellResult;
        use cloud_terrastodon_shell::NotebookDataChange;
        use cloud_terrastodon_shell::ShellEntraGroupSelection;
        use cloud_terrastodon_shell::ShellEntraGroupSummary;
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let snapshot = NotebookRegistry::create(
            &store,
            "Offline".into(),
            (0..3)
                .map(|i| ShellNotebookCell::Code(format!("echo {i}")))
                .collect(),
        )?;
        let id = snapshot.id;
        let mut registry = NotebookRegistry::with_store(store.clone());
        registry.accept(&Context::default(), snapshot);
        let ws = registry.open.get_mut(&id).unwrap();
        let (account, group) = selected_entra_group_fixture()?;
        for (index, cell) in ws.cells.iter().enumerate() {
            let selection = ShellEntraGroupSelection::new(account, vec![group.clone()]);
            let output = if index == 1 {
                CliOutput::facet(selection.into_demo_selection())
            } else {
                CliOutput::facet(selection)
            };
            ws.variables.notebook_outputs.record(
                id,
                cell.cell_uuid,
                None,
                &cell.source,
                NotebookCellResult::Success(output),
            );
        }
        ws.save_cells(
            &store,
            &ws.cells.iter().take(2).map(|c| c.cell_uuid).collect(),
            true,
        );
        ws.variables.set("sample", CliOutput::facet(91_u64))?;
        ws.enqueue(
            &store,
            Some(NotebookEventKind::SaveVariable {
                name: "sample".into(),
                enabled: true,
            }),
            vec![NotebookDataChange::variable("sample".into(), &ws.variables)],
        );
        // Exit immediately, without letting a frame poll either pending edit.
        ws.flush_on_exit(std::time::Instant::now() + Duration::from_secs(10))?;
        assert!(ws.writes.is_empty());
        drop(registry);
        let ctx = Context::default();
        let mut reopened = NotebookRegistry::with_store(store);
        tokio::time::timeout(Duration::from_secs(10), async {
            while !reopened.open.contains_key(&id) {
                let mut frame = ctx.run_ui(Default::default(), |ui| reopened.refresh_open(ui, id));
                frame.textures_delta.clear();
                tokio::task::yield_now().await;
            }
        })
        .await?;
        let ws = &reopened.open[&id];
        let result = ws
            .variables
            .notebook_outputs
            .get(id, ws.cells[1].cell_uuid, None, None)
            .unwrap();
        let NotebookCellResult::Success(value) = result.as_ref() else {
            panic!()
        };
        assert_eq!(
            value
                .peek_facet()
                .unwrap()
                .get::<ShellEntraGroupSelection<ShellEntraGroupSummary>>()?
                .account(),
            account
        );
        assert!(ws.cells[0].has_result() && ws.cells[1].has_result());
        assert!(!ws.cells[2].has_result());
        assert!(ws.cells.iter().all(|cell| !cell.has_task()));
        assert_eq!(
            *ws.variables
                .get("sample")
                .unwrap()
                .peek_facet()
                .unwrap()
                .get::<u64>()?,
            91
        );
        Ok(())
    }

    #[tokio::test]
    async fn notebook_frames_reuse_snapshot_then_refresh_agent_edits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().to_owned());
        let id = store.create("First", ExecutionOrigin::User)?.id;
        let mut registry = NotebookRegistry::with_store(store.clone());
        let ctx = Context::default();
        let frame = |registry: &mut NotebookRegistry| {
            let mut output = ctx.run_ui(Default::default(), |ui| registry.refresh_open(ui, id));
            output.textures_delta.clear();
            output.viewport_output[&ViewportId::ROOT].repaint_delay
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            while !registry.open.contains_key(&id) {
                frame(&mut registry);
                tokio::task::yield_now().await;
            }
        })
        .await?;
        tokio::time::timeout(Duration::from_secs(5), async {
            while frame(&mut registry) != Duration::MAX {
                tokio::task::yield_now().await;
            }
        })
        .await?;
        let before = registry.open[&id].revision;
        store.append_event(
            id,
            ExecutionOrigin::Agent,
            NotebookEventKind::CellInserted {
                cell_id: NotebookCellId::new(),
                index: 0,
                kind: NotebookCellKind::Code,
                name: None,
                source: "echo hi".into(),
                disclosure: NotebookCellDisclosure::Private,
            },
        )?;
        for _ in 0..5 {
            frame(&mut registry);
            assert_eq!(registry.open[&id].revision, before);
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            while registry.open[&id].revision == before {
                frame(&mut registry);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        assert_eq!(registry.open[&id].cells[0].source, "echo hi");
        Ok(())
    }

    #[tokio::test]
    async fn multi_notebook_registry_creates_templates_syncs_agent_edits_and_scrubs_history()
    -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "cloud-terrastodon-notebook-registry-test-{}",
            NotebookId::new()
        ));
        let store = NotebookStore::new(dir.join("notebooks"));
        let mut registry = NotebookRegistry::with_store(store.clone());
        let ctx = Context::default();

        let first = NotebookRegistry::create(
            &store,
            "Incident Triage".into(),
            vec![ShellNotebookCell::Code(String::new())],
        )?;
        let first_id = first.id;
        registry.accept(&ctx, first);
        let template_cells: Vec<ShellNotebookCell> =
            facet_json::from_str(GROUP_ACCESS_REVIEW_NOTEBOOK)?;
        let template_count = template_cells.len();
        let review =
            NotebookRegistry::create(&store, "Group access review".into(), template_cells)?;
        let review_id = review.id;
        registry.accept(&ctx, review);
        registry.summaries = store.list()?;

        assert_eq!(registry.summaries.len(), 2);
        assert_eq!(registry.title_for(first_id), Some("Incident Triage"));
        assert_eq!(registry.title_for(review_id), Some("Group access review"));
        assert_eq!(
            registry.open.get_mut(&review_id).map(|ws| ws.cells.len()),
            Some(template_count)
        );

        // Toggle cell 0 disclosure to SharedWithAgent and verify persistence.
        {
            let ws = registry.open.get_mut(&first_id).unwrap();
            assert_eq!(ws.cells.len(), 1);
            assert_eq!(ws.cells[0].disclosure, NotebookCellDisclosure::Private);
            ws.cells[0].source = "echo baseline".to_owned();
            ws.commit_cell_source(&store, 0);
            ws.record_cell_disclosure(&store, 0, NotebookCellDisclosure::SharedWithAgent);
        }
        let ws = registry.open.get_mut(&first_id).unwrap();
        while !ws.writes.is_empty() {
            ws.poll_writes();
            tokio::task::yield_now().await;
        }
        let rev_before_agent = registry.open.get_mut(&first_id).unwrap().revision;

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

        registry.accept(&ctx, store.snapshot(first_id, None)?);
        // Opening/syncing pulls the Agent's new cell into the live workspace without losing cell 0.
        {
            let ws = registry.open.get_mut(&first_id).unwrap();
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
            let ws = registry.open.get_mut(&first_id).unwrap();
            ws.apply_snapshot(store.restore_revision(
                first_id,
                rev_before_agent,
                ExecutionOrigin::User,
            )?);
            assert_eq!(ws.cells.len(), 1);
            assert_eq!(ws.cells[0].source, "echo baseline");
        }
        assert_eq!(
            store.load_events(first_id)?.len(),
            events_before_scrub.len() + 1
        );

        // Forking at the Agent-curated revision produces an independent 3rd Notebook.
        let agent_rev = NotebookRevision::new(rev_before_agent.as_u64() + 1);
        let fork = store.fork(
            first_id,
            Some(agent_rev),
            "Triage Fork",
            ExecutionOrigin::User,
        )?;
        let forked_id = fork.id;
        registry.accept(&ctx, fork);
        registry.summaries = store.list()?;
        assert_ne!(forked_id, first_id);
        assert_eq!(registry.summaries.len(), 3);
        let forked = registry.open.get_mut(&forked_id).unwrap();
        assert_eq!(forked.cells.len(), 2);
        assert_eq!(forked.cells[1].source, "## Findings\nBaseline verified.");
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
