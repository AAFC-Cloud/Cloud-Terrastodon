use crate::NotebookCellId;
use crate::NotebookHostReply;
use crate::NotebookHostRequest;
use crate::NotebookId;
use crate::NotebookRunId;
use crate::NotebookSessionStatus;
use crate::NotebookShowArgs;
use crate::NotebookStore;
use crate::WindowAction;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) fn resolve_notebook(
    explicit: Option<NotebookId>,
    executor: &CloudTerrastodonExecutor,
) -> Result<NotebookId> {
    NotebookShowArgs::resolve_notebook_id(explicit, executor)
}

pub(crate) async fn request(
    pid: Option<u32>,
    request: NotebookHostRequest,
) -> Result<NotebookHostReply> {
    let text = crate::agent_window::request(
        pid,
        WindowAction::Notebook {
            request: facet_json::to_string(&request)?,
        },
        None,
    )
    .await?;
    Ok(facet_json::from_str(&text)?)
}

pub(crate) async fn wait_for_run(
    pid: Option<u32>,
    notebook: NotebookId,
    run: Option<NotebookRunId>,
    executor: &CloudTerrastodonExecutor,
) -> Result<NotebookSessionStatus> {
    loop {
        executor.cancellation().bail_if_cancelled()?;
        let reply = request(pid, NotebookHostRequest::Status { notebook, run }).await?;
        let status = reply.status().clone();
        if status.idle {
            return Ok(status);
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

pub(crate) async fn wait_for_cell(
    pid: Option<u32>,
    notebook: NotebookId,
    selector: &str,
    mut run: Option<NotebookRunId>,
    store: &NotebookStore,
    executor: &CloudTerrastodonExecutor,
) -> Result<NotebookSessionStatus> {
    let cell_id = resolve_cell(store, notebook, selector)?;
    loop {
        executor.cancellation().bail_if_cancelled()?;
        let reply = request(pid, NotebookHostRequest::Status { notebook, run }).await?;
        let status = reply.status().clone();
        run = status.run.as_ref().map(|r| r.id);
        if let Some(run) = &status.run {
            if let Some(cell) = run.cell(cell_id)
                && cell.status.is_terminal()
            {
                return Ok(status);
            }
            if run.is_idle() {
                return Err(eyre!(
                    "cell {cell_id} is not part of the last run in notebook {notebook}"
                ));
            }
        } else if status.idle {
            return Err(eyre!(
                "cell {cell_id} has no active or retained run in notebook {notebook}"
            ));
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

pub(crate) fn resolve_cell(
    store: &NotebookStore,
    notebook: NotebookId,
    selector: &str,
) -> Result<NotebookCellId> {
    let snapshot = store.snapshot(notebook, None)?;
    let (_, cell) = snapshot.resolve_cell(selector)?;
    ensure!(
        cell.kind == crate::NotebookCellKind::Code,
        "cell {selector} is Markdown and cannot be run"
    );
    Ok(cell.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_request_round_trips_through_the_rpc_payload() -> Result<()> {
        let request = NotebookHostRequest::RunAll {
            caller: None,
            notebook: NotebookId::new(),
        };
        let payload = facet_json::to_string(&request)?;
        assert_eq!(
            facet_json::from_str::<NotebookHostRequest>(&payload)?,
            request
        );
        Ok(())
    }
}
