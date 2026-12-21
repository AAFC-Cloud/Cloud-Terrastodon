use crate::app::MyApp;
use crate::notebook_workspace::NotebookWorkspace;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookCellOutputSnapshot;
use cloud_terrastodon_shell::NotebookHostReply;
use cloud_terrastodon_shell::NotebookHostRequest;
use cloud_terrastodon_shell::NotebookRunId;
use cloud_terrastodon_shell::NotebookSessionStatus;
use cloud_terrastodon_shell::NotebookSnapshot;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use teamy_cancellation::CancellationScope;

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
        snapshot: NotebookSnapshot,
    ) -> Result<NotebookHostReply> {
        let notebook = request.notebook();
        if !matches!(request, NotebookHostRequest::CellOutput { .. }) {
            self.notebooks.accept(ctx, snapshot.clone());
        }
        let workspace = self
            .notebooks
            .open
            .get_mut(&notebook)
            .ok_or_else(|| eyre!("Notebook {notebook} is not open in this window"))?;
        workspace.remember_finished_run();
        let reply = match request {
            NotebookHostRequest::CellOutput { cell, .. } => {
                shared_cell_output(workspace, &snapshot, cell, self.executor.cancellation())?
            }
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

// A window request never confers human access. Both the stored disclosure and
// the current UI state must permit sharing, including while a write is queued.
fn shared_cell_output(
    workspace: &NotebookWorkspace,
    snapshot: &NotebookSnapshot,
    cell: NotebookCellId,
    scope: &CancellationScope,
) -> Result<NotebookHostReply> {
    let saved = snapshot
        .cells
        .iter()
        .find(|entry| entry.id == cell)
        .ok_or_else(|| eyre!("No such cell in notebook {}", snapshot.id))?;
    let live = workspace
        .cells
        .iter()
        .find(|entry| entry.cell_uuid == cell)
        .ok_or_else(|| eyre!("Cell {cell} is not loaded in this window"))?;
    ensure!(
        saved.disclosure.allows_agent_read() && live.disclosure.allows_agent_read(),
        "Cell {cell} is Private. Select 'Shared with agent' in the notebook to allow window reads"
    );
    ensure!(live.source == saved.source, "Cell {cell} has unsaved edits");
    let outcome = workspace
        .variables
        .notebook_outputs
        .get(snapshot.id, cell, None, Some(&saved.source))
        .ok_or_else(|| eyre!("No result for cell {cell} in this window. Run it first."))?;
    Ok(NotebookHostReply::CellOutput {
        output: Box::new(NotebookCellOutputSnapshot::capture(cell, &outcome, scope)?),
        status: workspace.session_status(),
    })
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
    fn notebook_window_shares_only_current_visible_cell_results() -> Result<()> {
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_app::output::CommandError;
        use cloud_terrastodon_execution::DisclosurePolicy;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_shell::NotebookCellDisclosure;
        use cloud_terrastodon_shell::NotebookCellResult;
        use cloud_terrastodon_shell::NotebookCellState;
        use cloud_terrastodon_shell::NotebookStore;
        use eframe::egui::Context;
        use teamy_cancellation::CancellationToken;

        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().into());
        let mut snapshot = store.create("Result inspection", ExecutionOrigin::User)?;
        let id = NotebookCellId::new();
        let source = "echo visible";
        snapshot.cells.push(NotebookCellState::new(
            id,
            NotebookCellKind::Code,
            None,
            source.into(),
            NotebookCellDisclosure::SharedWithAgent,
        ));
        let mut book = NotebookWorkspace::from_snapshot(&Context::default(), snapshot.clone());
        let results = book.variables.notebook_outputs.clone();
        let record = |source, value| results.record(snapshot.id, id, None, source, value);
        CancellationToken::new().with_scope(|scope| {
            let read = |book: &NotebookWorkspace| -> Result<CliOutput> {
                let reply = shared_cell_output(book, &snapshot, id, &scope)?;
                let text = facet_json::to_string(&reply)?;
                let NotebookHostReply::CellOutput { output, .. } =
                    facet_json::from_str::<NotebookHostReply>(&text)?
                else {
                    eyre::bail!("Expected a cell result");
                };
                assert_eq!(output.cell, id);
                Ok(output.into_output())
            };
            assert!(read(&book).is_err());
            record(
                source,
                NotebookCellResult::Success(
                    CliOutput::facet("visible".to_owned()).with_max_share_tokens(87),
                ),
            );
            let shown = read(&book)?;
            assert_eq!(shown.max_share_tokens(), Some(87));
            assert!(shown.peek_facet().unwrap().into_result()?.ok().is_some());
            book.cells[0].disclosure = NotebookCellDisclosure::Private;
            assert!(read(&book).is_err());
            book.cells[0].disclosure = NotebookCellDisclosure::SharedWithAgent;
            book.cells[0].source.push_str(" edited");
            assert!(read(&book).is_err());
            book.cells[0].source = source.into();
            record(
                "echo stale",
                NotebookCellResult::Success(CliOutput::facet(1u32)),
            );
            assert!(read(&book).is_err());
            record(
                source,
                NotebookCellResult::Success(
                    CliOutput::facet(1u32).with_disclosure(DisclosurePolicy::Hidden),
                ),
            );
            assert!(read(&book).is_err());

            let error = eyre!("inner failure").wrap_err("reading row");
            record(
                source,
                NotebookCellResult::Failure {
                    styled_report: None,
                    error: CommandError::capture(&error, format!("{error:#}")),
                    provenance: NotebookCellResult::failure_provenance(
                        source,
                        &error,
                        &book.variables,
                    ),
                },
            );
            let failed = read(&book)?;
            let diagnostic = failed
                .peek_facet()
                .unwrap()
                .into_result()?
                .err()
                .unwrap()
                .get::<CommandError>()?;
            assert_eq!(diagnostic.causes, ["inner failure"]);
            assert_eq!(diagnostic.message, "reading row");
            Ok(())
        })
    }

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
