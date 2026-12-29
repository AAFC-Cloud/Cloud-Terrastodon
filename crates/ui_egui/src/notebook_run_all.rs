use crate::notebook_cell::NotebookCell;
use crate::notebook_run_progress::NotebookRunProgress;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellRunStatus;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookRevision;
use cloud_terrastodon_shell::NotebookRun;
use cloud_terrastodon_shell::NotebookRunId;
use cloud_terrastodon_shell::NotebookRunKind;
use cloud_terrastodon_shell::NotebookRunState;
use cloud_terrastodon_shell::NotebookSessionStatus;

/// Host-owned scheduler for one Notebook. It freezes source and order when a
/// run starts, so an edit cannot silently replace queued work.
#[derive(Default)]
pub(crate) enum NotebookRunAll {
    #[default]
    Idle,
    Running {
        caller: CallerPrincipal,
        run: NotebookRun,
    },
    Stopped {
        reason: String,
        run: Option<NotebookRun>,
    },
    Complete {
        run: NotebookRun,
    },
}

impl NotebookRunAll {
    pub fn caller(&self) -> Option<&CallerPrincipal> {
        if let Self::Running { caller, .. } = self {
            Some(caller)
        } else {
            None
        }
    }
    pub fn running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    pub fn run(&self) -> Option<&NotebookRun> {
        match self {
            Self::Running { run, .. } | Self::Complete { run } => Some(run),
            Self::Stopped { run, .. } => run.as_ref(),
            Self::Idle => None,
        }
    }

    pub fn run_id(&self) -> Option<NotebookRunId> {
        self.run().map(|run| run.id)
    }

    #[cfg(test)]
    pub fn start(&mut self, cells: &[NotebookCell]) {
        let _ = self.start_run_all(cells);
    }

    #[cfg(test)]
    pub fn start_run_all(&mut self, cells: &[NotebookCell]) -> NotebookRunId {
        self.start_run_all_at(cells, NotebookRevision::INITIAL, CallerPrincipal::Human)
    }

    pub fn start_run_all_at(
        &mut self,
        cells: &[NotebookCell],
        revision: NotebookRevision,
        caller: CallerPrincipal,
    ) -> NotebookRunId {
        if let Some(run) = self.run()
            && !run.is_idle()
        {
            return run.id;
        }
        let run = NotebookRun::new(
            NotebookRunKind::RunAll,
            cells
                .iter()
                .filter(|cell| !cell.markdown && !cell.source.trim().is_empty())
                .map(|cell| (cell.cell_uuid, cell.source.clone(), revision)),
        );
        let id = run.id;
        *self = Self::Running { run, caller };
        id
    }

    pub fn start_cell_at(
        &mut self,
        cell: &NotebookCell,
        revision: NotebookRevision,
        caller: CallerPrincipal,
    ) -> Option<NotebookRunId> {
        if self.running() {
            return None;
        }
        let run = NotebookRun::new(
            NotebookRunKind::Cell,
            [(cell.cell_uuid, cell.source.clone(), revision)],
        );
        let id = run.id;
        *self = Self::Running { run, caller };
        Some(id)
    }

    pub fn pause(&mut self) {
        if let Self::Running { run, .. } = self {
            run.pause();
        }
    }

    pub fn resume(&mut self) {
        if let Self::Running { run, .. } = self {
            run.resume();
        }
    }

    pub fn cancel(&mut self, cells: &mut [NotebookCell], reason: impl Into<String>) {
        self.stop(cells, reason.into(), true);
    }

    pub fn cancel_cell(
        &mut self,
        cells: &mut [NotebookCell],
        cell_id: NotebookCellId,
        reason: impl Into<String>,
    ) -> Option<NotebookRunId> {
        let Self::Running { run, .. } = self else {
            return None;
        };
        let id = run.id;
        let revision = run.cancel_cell(cell_id, reason);
        if let Some(revision) = revision
            && let Some(cell) = cells.iter_mut().find(|cell| cell.cell_uuid == cell_id)
        {
            cell.stop_scheduled(revision, true);
        }
        if run.is_idle() {
            let run = match std::mem::replace(self, Self::Idle) {
                Self::Running { run, .. } => run,
                other => {
                    *self = other;
                    return Some(id);
                }
            };
            let reason = run
                .message
                .clone()
                .unwrap_or_else(|| run.state.label().into());
            *self = match run.state {
                NotebookRunState::Completed => Self::Complete { run },
                _ => Self::Stopped {
                    reason,
                    run: Some(run),
                },
            };
        }
        Some(id)
    }

    pub fn stop(&mut self, cells: &mut [NotebookCell], reason: String, cancel_task: bool) {
        let Self::Running { run, .. } = self else {
            return;
        };
        for foreground in run.cells.iter().filter(|c| c.status.is_active()) {
            if let Some(revision) = foreground.run_revision
                && let Some(cell) = cells
                    .iter_mut()
                    .find(|cell| cell.cell_uuid == foreground.cell_id)
            {
                cell.stop_scheduled(revision, cancel_task);
            }
        }
        run.cancel(reason.clone());
        let run = run.clone();
        *self = Self::Stopped {
            reason,
            run: Some(run),
        };
    }

    pub fn track(&mut self, id: NotebookCellId, revision: u64) {
        if let Self::Running { run, .. } = self {
            run.track(id, revision);
        }
    }

    pub fn waiting_for(&self, cell: &NotebookCell) -> bool {
        self.run().is_some_and(|run| {
            run.cell(cell.cell_uuid)
                .is_some_and(|run| run.status == NotebookCellRunStatus::Running)
        })
    }

    /// Called once per frame after available bindings and completions were
    /// published. Launch at most one cell before rechecking background failures.
    pub fn poll(&mut self, cells: &mut [NotebookCell]) -> Option<usize> {
        let Self::Running { run, .. } = self else {
            return None;
        };
        // Consecutive input requests may wait together. Before any other
        // cell runs, all of their ordinary variable assignments must finish.
        let next_is_input = run
            .cells
            .iter()
            .find(|c| c.status == NotebookCellRunStatus::Queued)
            .is_some_and(|c| {
                let mut words = c.source.split_whitespace();
                let command = match words.next() {
                    Some("ct") => words.next(),
                    command => command,
                };
                command == Some("solicit") && !c.source.contains([';', '|'])
            });
        let observations: Vec<(NotebookCellId, u64)> = run
            .cells
            .iter()
            .filter_map(|cell| {
                cell.run_revision
                    .filter(|_| cell.status.is_active())
                    .map(|revision| (cell.cell_id, revision))
            })
            .collect();
        for (cell_id, revision) in observations {
            let Some(cell) = cells.iter().find(|cell| cell.cell_uuid == cell_id) else {
                run.fail("A running cell was removed");
                break;
            };
            let status = match cell.scheduled_status(revision) {
                NotebookRunProgress::Waiting if next_is_input && cell.solicitation.is_some() => {
                    NotebookCellRunStatus::Background
                }
                NotebookRunProgress::Waiting if cell.at_pause() => NotebookCellRunStatus::Paused,
                NotebookRunProgress::Waiting if cell.needs_response() => {
                    NotebookCellRunStatus::WaitingForApproval
                }
                NotebookRunProgress::Waiting => NotebookCellRunStatus::Running,
                NotebookRunProgress::Background => NotebookCellRunStatus::Background,
                NotebookRunProgress::Complete => NotebookCellRunStatus::Completed,
                NotebookRunProgress::Stopped => NotebookCellRunStatus::Failed,
            };
            let stop_after_failure: Vec<(NotebookCellId, u64)> =
                if status == NotebookCellRunStatus::Failed {
                    run.cells
                        .iter()
                        .filter(|other| other.cell_id != cell_id)
                        .filter(|other| {
                            matches!(
                                other.status,
                                NotebookCellRunStatus::Running
                                    | NotebookCellRunStatus::WaitingForApproval
                                    | NotebookCellRunStatus::Paused
                                    | NotebookCellRunStatus::Background
                            )
                        })
                        .filter_map(|other| {
                            other.run_revision.map(|revision| (other.cell_id, revision))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
            run.observe(cell_id, status);
            for (other_id, other_revision) in stop_after_failure {
                if let Some(other) = cells.iter_mut().find(|cell| cell.cell_uuid == other_id) {
                    other.stop_scheduled(other_revision, false);
                }
            }
            if run.state.is_terminal() {
                break;
            }
        }
        run.finish_if_done();
        let paused = run.state == NotebookRunState::Paused;
        if run.state.is_terminal() {
            let reason = run
                .message
                .clone()
                .unwrap_or_else(|| run.state.label().into());
            let run = match std::mem::replace(self, Self::Idle) {
                Self::Running { run, .. } => run,
                other => {
                    *self = other;
                    return None;
                }
            };
            *self = match run.state {
                NotebookRunState::Completed => Self::Complete { run },
                _ => Self::Stopped {
                    reason,
                    run: Some(run),
                },
            };
            return None;
        }
        if paused {
            return None;
        }
        let (id, source) = run.next_launch()?;
        let index = cells
            .iter()
            .position(|cell| cell.cell_uuid == id && !cell.markdown && cell.source == source);
        if index.is_none() {
            run.fail("A queued cell changed or was removed");
            self.settle_terminal();
        }
        index
    }

    fn settle_terminal(&mut self) -> bool {
        let Self::Running { run, .. } = self else {
            return false;
        };
        if !run.state.is_terminal() {
            return false;
        }
        let reason = run
            .message
            .clone()
            .unwrap_or_else(|| run.state.label().into());
        let run = match std::mem::replace(self, Self::Idle) {
            Self::Running { run, .. } => run,
            other => {
                *self = other;
                return true;
            }
        };
        *self = match run.state {
            NotebookRunState::Completed => Self::Complete { run },
            _ => Self::Stopped {
                reason,
                run: Some(run),
            },
        };
        true
    }

    pub fn status(&self, notebook_id: NotebookId) -> NotebookSessionStatus {
        match self {
            Self::Idle => NotebookSessionStatus::stopped(notebook_id),
            Self::Running { run, .. } => NotebookSessionStatus {
                notebook_id,
                host_pid: std::process::id(),
                retained_shell_memory: None,
                run: Some(run.clone()),
                paused: run.state == NotebookRunState::Paused,
                idle: run.is_idle(),
                message: run.message.clone(),
            },
            Self::Stopped { reason, run } => NotebookSessionStatus {
                notebook_id,
                host_pid: std::process::id(),
                retained_shell_memory: None,
                run: run.clone(),
                paused: false,
                idle: run.as_ref().is_none_or(NotebookRun::is_idle),
                message: Some(reason.clone()),
            },
            Self::Complete { run } => NotebookSessionStatus {
                notebook_id,
                host_pid: std::process::id(),
                retained_shell_memory: None,
                run: Some(run.clone()),
                paused: false,
                idle: true,
                message: run.message.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook_cell::NotebookCellTrust;
    use cloud_terrastodon_shell::NotebookId;

    #[test]
    fn agent_run_keeps_caller_across_pause() {
        let mut cells = vec![NotebookCell::new(
            1,
            false,
            "echo one".into(),
            NotebookCellTrust::Trusted,
        )];
        let mut run = NotebookRunAll::default();
        let agent = CallerPrincipal::AgentChat {
            chat_id: "a".into(),
        };
        run.start_run_all_at(&cells, NotebookRevision::INITIAL, agent.clone());
        run.pause();
        run.start_run_all(&cells);
        run.resume();
        assert_eq!(run.poll(&mut cells), Some(0));
        let caller = cells[0].cell_caller("n", run.caller().unwrap());
        assert!(!caller.is_human());
        assert_eq!(caller.chat_id(), Some("a"));
        assert_eq!(caller.notebook_id(), Some("n"));
    }
    #[test]
    fn host_pause_continue_and_cancel_drive_real_cells() {
        let mut cells = vec![NotebookCell::new(
            1,
            false,
            "echo one".into(),
            NotebookCellTrust::Trusted,
        )];
        let mut run = NotebookRunAll::default();
        run.start_run_all(&cells);
        assert!(!run.status(NotebookId::new()).idle);
        run.pause();
        assert!(run.poll(&mut cells).is_none());
        run.resume();
        assert_eq!(run.poll(&mut cells), Some(0));
        run.track(cells[0].cell_uuid, 0);
        let cancellation = cells[0].begin_test_run();
        run.cancel(&mut cells, "test");
        assert!(!run.running());
        assert!(cancellation.is_cancelled());
    }
}
