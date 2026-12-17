use crate::NotebookCellId;
use crate::NotebookCellRun;
use crate::NotebookCellRunStatus;
use crate::NotebookRevision;
use crate::NotebookRunId;
use crate::NotebookRunKind;
use crate::NotebookRunState;
use facet::Facet;
use jiff::Timestamp;

/// Host-owned state for one run-all sequence or standalone cell run.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookRun {
    pub id: NotebookRunId,
    pub kind: NotebookRunKind,
    pub state: NotebookRunState,
    pub cells: Vec<NotebookCellRun>,
    pub started_at: Timestamp,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub finished_at: Option<Timestamp>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub message: Option<String>,
}

impl NotebookRun {
    pub fn new(
        kind: NotebookRunKind,
        cells: impl IntoIterator<Item = (NotebookCellId, String, NotebookRevision)>,
    ) -> Self {
        let cells = cells
            .into_iter()
            .map(|(cell_id, source, revision)| NotebookCellRun::queued(cell_id, source, revision))
            .collect();
        Self {
            id: NotebookRunId::new(),
            kind,
            state: NotebookRunState::Running,
            cells,
            started_at: Timestamp::now(),
            finished_at: None,
            message: None,
        }
    }

    pub fn pause(&mut self) {
        if self.state == NotebookRunState::Running {
            self.state = NotebookRunState::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.state == NotebookRunState::Paused {
            self.state = NotebookRunState::Running;
        }
    }

    /// Background jobs have independent session leases and remain controllable.
    pub fn cancel(&mut self, reason: impl Into<String>) {
        if self.state.is_terminal() {
            return;
        }
        let reason = reason.into();
        for cell in &mut self.cells {
            match cell.status {
                NotebookCellRunStatus::Queued => {
                    cell.finish(NotebookCellRunStatus::Superseded, Some(reason.clone()));
                }
                NotebookCellRunStatus::Running
                | NotebookCellRunStatus::WaitingForApproval
                | NotebookCellRunStatus::Paused => {
                    cell.finish(NotebookCellRunStatus::Cancelled, Some(reason.clone()));
                }
                _ => {}
            }
        }
        self.state = NotebookRunState::Cancelled;
        self.finished_at = Some(Timestamp::now());
        self.message = Some(reason);
    }

    /// Cancel one cell and return the live UI revision to stop, when launched.
    pub fn cancel_cell(
        &mut self,
        cell_id: NotebookCellId,
        reason: impl Into<String>,
    ) -> Option<u64> {
        let reason = reason.into();
        let cell = self.cells.iter_mut().find(|cell| cell.cell_id == cell_id)?;
        if cell.status.is_terminal() {
            return None;
        }
        let revision = cell.run_revision;
        cell.finish(NotebookCellRunStatus::Cancelled, Some(reason));
        self.finish_if_done();
        revision
    }

    /// Next queued cell that may launch. Background cells do not block later
    /// cells; a foreground cell awaiting approval does.
    pub fn next_launch(&mut self) -> Option<(NotebookCellId, String)> {
        if self.state != NotebookRunState::Running {
            return None;
        }
        if self.cells.iter().any(|cell| {
            matches!(
                cell.status,
                NotebookCellRunStatus::Running
                    | NotebookCellRunStatus::WaitingForApproval
                    | NotebookCellRunStatus::Paused
            )
        }) {
            return None;
        }
        let cell = self
            .cells
            .iter_mut()
            .find(|cell| cell.status == NotebookCellRunStatus::Queued)?;
        cell.status = NotebookCellRunStatus::Running;
        cell.started_at = Some(Timestamp::now());
        Some((cell.cell_id, cell.source.clone()))
    }

    pub fn track(&mut self, cell_id: NotebookCellId, run_revision: u64) {
        if let Some(cell) = self.cells.iter_mut().find(|cell| cell.cell_id == cell_id) {
            cell.run_revision = Some(run_revision);
        }
    }

    pub fn observe(&mut self, cell_id: NotebookCellId, status: NotebookCellRunStatus) {
        let Some(cell) = self.cells.iter_mut().find(|cell| cell.cell_id == cell_id) else {
            return;
        };
        if cell.status.is_terminal() {
            return;
        }
        match status {
            NotebookCellRunStatus::WaitingForApproval
            | NotebookCellRunStatus::Paused
            | NotebookCellRunStatus::Background
            | NotebookCellRunStatus::Running => {
                cell.status = status;
            }
            NotebookCellRunStatus::Completed => {
                cell.finish(NotebookCellRunStatus::Completed, None);
                self.finish_if_done();
            }
            NotebookCellRunStatus::Failed => {
                cell.finish(NotebookCellRunStatus::Failed, None);
                self.fail("A cell failed, stopped or was replaced");
            }
            _ => {}
        }
    }

    pub fn fail(&mut self, reason: impl Into<String>) {
        if self.state.is_terminal() {
            return;
        }
        let reason = reason.into();
        for cell in &mut self.cells {
            match cell.status {
                NotebookCellRunStatus::Queued => {
                    cell.finish(NotebookCellRunStatus::Superseded, Some(reason.clone()));
                }
                NotebookCellRunStatus::Running
                | NotebookCellRunStatus::WaitingForApproval
                | NotebookCellRunStatus::Paused
                | NotebookCellRunStatus::Background => {
                    cell.finish(NotebookCellRunStatus::Failed, Some(reason.clone()));
                }
                _ => {}
            }
        }
        self.state = NotebookRunState::Failed;
        self.finished_at = Some(Timestamp::now());
        self.message = Some(reason);
    }

    pub fn finish_if_done(&mut self) {
        if self.state.is_terminal() {
            return;
        }
        if self.cells.iter().all(|cell| cell.status.is_terminal()) {
            self.state = NotebookRunState::Completed;
            self.finished_at = Some(Timestamp::now());
        }
    }

    pub fn is_idle(&self) -> bool {
        self.state.is_terminal()
    }

    pub fn foreground_cell(&self) -> Option<&NotebookCellRun> {
        self.cells.iter().find(|cell| {
            matches!(
                cell.status,
                NotebookCellRunStatus::Running
                    | NotebookCellRunStatus::WaitingForApproval
                    | NotebookCellRunStatus::Paused
            )
        })
    }

    pub fn cell(&self, cell_id: NotebookCellId) -> Option<&NotebookCellRun> {
        self.cells.iter().find(|cell| cell.cell_id == cell_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(cell: NotebookCellId) -> (NotebookCellId, String, NotebookRevision) {
        (cell, format!("echo {cell}"), NotebookRevision::INITIAL)
    }

    #[test]
    fn foreground_pause_requires_continue_and_background_prevents_idle() {
        let producer = NotebookCellId::new();
        let gate = NotebookCellId::new();
        let last = NotebookCellId::new();
        let mut run = NotebookRun::new(
            NotebookRunKind::RunAll,
            [source(producer), source(gate), source(last)],
        );
        assert_eq!(run.next_launch().unwrap().0, producer);
        run.track(producer, 1);
        run.observe(producer, NotebookCellRunStatus::Background);
        assert_eq!(run.next_launch().unwrap().0, gate);
        run.track(gate, 1);
        run.observe(gate, NotebookCellRunStatus::Paused);
        assert!(run.next_launch().is_none());
        assert!(!run.is_idle());
        run.observe(gate, NotebookCellRunStatus::Completed);
        assert_eq!(run.next_launch().unwrap().0, last);
        run.track(last, 1);
        run.observe(last, NotebookCellRunStatus::Completed);
        run.finish_if_done();
        assert!(!run.is_idle());
        run.observe(producer, NotebookCellRunStatus::Completed);
        run.finish_if_done();
        assert!(run.is_idle());
    }

    #[test]
    fn pause_holds_launches_while_background_work_continues() {
        let first = NotebookCellId::new();
        let second = NotebookCellId::new();
        let mut run = NotebookRun::new(NotebookRunKind::RunAll, [source(first), source(second)]);
        assert_eq!(run.next_launch().map(|(id, _)| id), Some(first));
        run.track(first, 1);
        run.pause();
        run.observe(first, NotebookCellRunStatus::Background);
        assert!(run.next_launch().is_none());
        run.resume();
        assert_eq!(run.next_launch().map(|(id, _)| id), Some(second));
        run.cancel("stop");
        assert_eq!(
            run.cell(first).unwrap().status,
            NotebookCellRunStatus::Background
        );
    }

    #[test]
    fn failure_supersedes_queued_cells_and_cancel_retains_a_finished_run() {
        let first = NotebookCellId::new();
        let second = NotebookCellId::new();
        let mut run = NotebookRun::new(NotebookRunKind::RunAll, [source(first), source(second)]);
        assert!(run.next_launch().is_some());
        run.observe(first, NotebookCellRunStatus::Failed);
        assert_eq!(run.state, NotebookRunState::Failed);
        assert_eq!(
            run.cell(second).map(|cell| cell.status),
            Some(NotebookCellRunStatus::Superseded)
        );

        let mut cancelled = NotebookRun::new(NotebookRunKind::Cell, [source(first)]);
        assert!(cancelled.next_launch().is_some());
        cancelled.cancel("stop");
        assert!(cancelled.is_idle());
        assert_eq!(cancelled.state, NotebookRunState::Cancelled);
    }
}
