use crate::app::MyApp;
use crate::notebook_workspace::NotebookWorkspace;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookHostReply;
use cloud_terrastodon_shell::NotebookHostRequest;
use cloud_terrastodon_shell::NotebookRunId;
use cloud_terrastodon_shell::NotebookSessionStatus;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

pub(crate) fn authorize_remote(request: &NotebookHostRequest) -> Result<()> {
    ensure!(
        !matches!(request, NotebookHostRequest::CellApprove { .. }),
        "Approve the cell interactively in the notebook window"
    );
    Ok(())
}

impl MyApp {
    /// Handle one typed Notebook host request from the window RPC listener.
    pub(crate) fn handle_notebook_host_request(
        &mut self,
        ctx: &eframe::egui::Context,
        request: NotebookHostRequest,
        snapshot: cloud_terrastodon_shell::NotebookSnapshot,
    ) -> Result<NotebookHostReply> {
        let notebook = request.notebook();
        self.notebooks.accept(ctx, snapshot.clone());
        let workspace = self
            .notebooks
            .open
            .get_mut(&notebook)
            .ok_or_else(|| eyre!("could not open notebook {notebook}"))?;
        workspace.remember_finished_run();
        let reply = match request {
            NotebookHostRequest::CellApprove { .. } => {
                eyre::bail!("Approve the cell interactively in the notebook window");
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
            NotebookHostRequest::RunAll { caller, .. } => {
                let NotebookWorkspace {
                    run_all,
                    cells,
                    revision,
                    ..
                } = workspace;
                let run = run_all.start_run_all_at(
                    cells.as_slice(),
                    *revision,
                    caller.unwrap_or(CallerPrincipal::AnonymousAgent),
                );
                NotebookHostReply::Started {
                    run,
                    status: run_all.status(notebook),
                }
            }
            NotebookHostRequest::CellStart {
                selector, caller, ..
            } => {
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
                    .start_cell_at(
                        cell,
                        *revision,
                        caller.unwrap_or(CallerPrincipal::AnonymousAgent),
                    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_requests_cannot_mint_cell_approvals() {
        assert!(
            authorize_remote(&NotebookHostRequest::CellApprove {
                notebook: Default::default(),
                run: Default::default(),
                cell: Default::default(),
                source: "echo test".into(),
            })
            .is_err()
        );
    }
}
