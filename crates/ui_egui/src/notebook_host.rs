use crate::app::MyApp;
use crate::notebook_workspace::NotebookWorkspace;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookHostReply;
use cloud_terrastodon_shell::NotebookHostRequest;
use cloud_terrastodon_shell::NotebookRunId;
use cloud_terrastodon_shell::NotebookSessionStatus;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

impl MyApp {
    /// Handle one typed Notebook host request from the window RPC listener.
    pub(crate) fn handle_notebook_host_request(
        &mut self,
        ctx: &eframe::egui::Context,
        request: NotebookHostRequest,
        snapshot: cloud_terrastodon_shell::NotebookSnapshot,
    ) -> Result<NotebookHostReply> {
        let notebook = request.notebook();
        self.notebooks.accept(snapshot.clone());
        let workspace = self
            .notebooks
            .open
            .get_mut(&notebook)
            .ok_or_else(|| eyre!("could not open notebook {notebook}"))?;
        workspace.remember_finished_run();
        let reply = match request {
            NotebookHostRequest::CellApprove {
                cell, run, source, ..
            } => {
                use cloud_terrastodon_shell::NotebookCellRunStatus;
                let current = workspace.run_all.status(notebook);
                let current = current
                    .run
                    .filter(|r| r.id == run)
                    .ok_or_else(|| eyre!("Stale notebook run"))?;
                ensure!(
                    current.cells.iter().any(|c| c.cell_id == cell
                        && c.source == source
                        && c.status == NotebookCellRunStatus::WaitingForApproval),
                    "No matching scheduled approval"
                );
                let profile = workspace.resolved_human_profile();
                let target = workspace
                    .cells
                    .iter_mut()
                    .find(|c| c.cell_uuid == cell)
                    .ok_or_else(|| eyre!("Unknown cell"))?;
                ensure!(
                    target.source == source && target.synced_source == source,
                    "Cell changed after scheduling"
                );
                let approval = target
                    .pending_approval
                    .as_mut()
                    .ok_or_else(|| eyre!("Review the cell in the notebook first"))?;
                ensure!(
                    !approval.stages.is_empty()
                        && approval
                            .stages
                            .iter()
                            .all(|(_, invocation, _)| invocation == &source),
                    "Approve dynamic or multi-stage requests in the notebook"
                );
                for (request, _, draft) in &mut approval.stages {
                    *draft = crate::agent_chat::PermitDraft::for_cell(request);
                }
                approval.also_grant_agent = false;
                let log = self
                    .agent_chat
                    .decision_log
                    .clone()
                    .ok_or_else(|| eyre!("Missing authorization log"))?;
                approval.record_grants(&log)?;
                let scope = approval.scope_context.clone();
                target.pending_approval = None;
                target.authorize_in_run(
                    ctx,
                    &workspace.variables,
                    &self.executor,
                    &self.work_cache,
                    &self.work_tracker,
                    scope,
                    &profile,
                    &log,
                    false,
                )?;
                ctx.request_repaint();
                accepted(
                    "Reviewed cell approved once",
                    workspace.run_all.status(notebook),
                )
            }
            NotebookHostRequest::Start { .. } => accepted(
                "Notebook host session is ready",
                workspace.run_all.status(notebook),
            ),
            NotebookHostRequest::Status { run, .. } => {
                let status = match run {
                    Some(id) if workspace.run_all.run_id() != Some(id) => workspace
                        .finished_runs
                        .get(&id)
                        .cloned()
                        .ok_or_else(|| eyre!("No retained run {id} in this session"))?,
                    _ => workspace.session_status(),
                };
                NotebookHostReply::Status(status)
            }
            NotebookHostRequest::Stop { .. } => {
                let NotebookWorkspace { run_all, cells, .. } = workspace;
                run_all.cancel(cells, "Stopped by user");
                accepted("Stopped the active Notebook run", run_all.status(notebook))
            }
            NotebookHostRequest::Pause { .. } => {
                workspace.run_all.pause();
                accepted(
                    "Paused new Notebook launches",
                    workspace.run_all.status(notebook),
                )
            }
            NotebookHostRequest::Continue { run, .. } => {
                if let Some(run) = run {
                    ensure_run_matches(workspace.run_all.run_id(), Some(run))?;
                    let status = workspace.run_all.status(notebook);
                    let id = status
                        .run
                        .as_ref()
                        .and_then(|r| {
                            r.cells.iter().find(|c| {
                                c.status == cloud_terrastodon_shell::NotebookCellRunStatus::Paused
                            })
                        })
                        .ok_or_else(|| eyre!("No foreground pause in run {run}"))?
                        .cell_id;
                    let target = workspace
                        .cells
                        .iter_mut()
                        .find(|c| c.cell_uuid == id)
                        .ok_or_else(|| eyre!("Missing paused cell"))?;
                    ensure!(target.resume_pause(), "This pause already ended");
                    ctx.request_repaint();
                }
                workspace.run_all.resume();
                accepted(
                    "Continued Notebook launches",
                    workspace.run_all.status(notebook),
                )
            }
            NotebookHostRequest::Cancel { run, .. } => {
                ensure_run_matches(workspace.run_all.run_id(), run)?;
                let NotebookWorkspace { run_all, cells, .. } = workspace;
                run_all.cancel(cells, "Cancelled by user");
                accepted("Cancelled the Notebook run", run_all.status(notebook))
            }
            NotebookHostRequest::RunAll { .. } => {
                let NotebookWorkspace {
                    run_all,
                    cells,
                    revision,
                    ..
                } = workspace;
                let run = run_all.start_run_all_at(cells.as_slice(), *revision);
                NotebookHostReply::Started {
                    run,
                    status: run_all.status(notebook),
                }
            }
            NotebookHostRequest::CellStart { selector, .. } => {
                let (_, saved) = snapshot.resolve_cell(&selector)?;
                ensure!(
                    saved.kind == NotebookCellKind::Code,
                    "cell {selector} is Markdown and cannot be run"
                );
                let NotebookWorkspace {
                    run_all,
                    cells,
                    revision,
                    ..
                } = workspace;
                let cell = cells
                    .iter()
                    .find(|cell| cell.cell_uuid == saved.id)
                    .ok_or_else(|| eyre!("cell {selector} is not loaded in the host"))?;
                ensure!(
                    cell.source == saved.source,
                    "cell {selector} has unsaved edits; save them before starting the run"
                );
                let run = run_all
                    .start_cell_at(cell, *revision)
                    .ok_or_else(|| eyre!("a Notebook run is already active"))?;
                NotebookHostReply::Started {
                    run,
                    status: run_all.status(notebook),
                }
            }
            NotebookHostRequest::CellCancel { selector, run, .. } => {
                ensure_run_matches(workspace.run_all.run_id(), run)?;

                let (_, saved) = snapshot.resolve_cell(&selector)?;
                let NotebookWorkspace { run_all, cells, .. } = workspace;
                let run = run_all.cancel_cell(cells, saved.id, "Cancelled by user");
                accepted(
                    match run {
                        Some(run) => format!("Cancelled cell {} in run {run}", saved.id),
                        None => format!("Cell {} is not in an active run", saved.id),
                    },
                    run_all.status(notebook),
                )
            }
        };
        Ok(reply)
    }
}

fn ensure_run_matches(
    active: Option<NotebookRunId>,
    requested: Option<NotebookRunId>,
) -> Result<()> {
    if let Some(requested) = requested {
        ensure!(
            active == Some(requested),
            "run {requested} is not the active run"
        );
    }
    Ok(())
}

fn accepted(message: impl Into<String>, status: NotebookSessionStatus) -> NotebookHostReply {
    NotebookHostReply::Accepted {
        message: message.into(),
        status,
    }
}
