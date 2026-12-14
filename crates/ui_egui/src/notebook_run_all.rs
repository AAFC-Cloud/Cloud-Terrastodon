use crate::notebook_cell::NotebookCell;
use crate::notebook_run_progress::NotebookRunProgress;
use cloud_terrastodon_shell::NotebookCellId;
use std::collections::VecDeque;

/// One press of Run all. Freeze code and ordering so an edit cannot silently
/// replace queued work. Check only runs launched by this scheduler.
#[derive(Default)]
pub(crate) enum NotebookRunAll {
    #[default]
    Idle,
    Running {
        queue: VecDeque<(NotebookCellId, String)>,
        foreground: Option<(NotebookCellId, u64)>,
        background: Vec<(NotebookCellId, u64)>,
    },
    Stopped(String),
    Complete,
}

impl NotebookRunAll {
    pub fn running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    pub fn start(&mut self, cells: &[NotebookCell]) {
        if self.running() {
            return;
        }
        *self = Self::Running {
            queue: cells
                .iter()
                .filter(|cell| !cell.markdown && !cell.source.trim().is_empty())
                .map(|cell| (cell.cell_uuid, cell.source.clone()))
                .collect(),
            foreground: None,
            background: Vec::new(),
        };
    }

    pub fn stop(&mut self, cells: &mut [NotebookCell], reason: String, cancel_task: bool) {
        if let Self::Running {
            foreground: Some((id, revision)),
            ..
        } = self
            && let Some(cell) = cells.iter_mut().find(|cell| cell.cell_uuid == *id)
        {
            cell.stop_scheduled(*revision, cancel_task);
        }
        *self = Self::Stopped(reason);
    }

    pub fn track(&mut self, id: NotebookCellId, revision: u64) {
        if let Self::Running { foreground, .. } = self {
            *foreground = Some((id, revision));
        }
    }

    pub fn waiting_for(&self, cell: &NotebookCell) -> bool {
        matches!(self, Self::Running { foreground: Some((id, _)), .. } if *id == cell.cell_uuid)
    }

    /// Called once per frame after all available bindings and completions were
    /// published. Launch at most one cell before rechecking background failures.
    pub fn poll(&mut self, cells: &mut [NotebookCell]) -> Option<usize> {
        let Self::Running {
            queue,
            foreground,
            background,
        } = self
        else {
            return None;
        };
        let progress = |(id, revision): (NotebookCellId, u64)| {
            cells
                .iter()
                .find(|cell| cell.cell_uuid == id)
                .map(|cell| cell.scheduled_status(revision))
                .unwrap_or(NotebookRunProgress::Stopped)
        };
        background.retain(|run| progress(*run) != NotebookRunProgress::Complete);
        if let Some(&(id, _)) = background
            .iter()
            .find(|run| progress(**run) == NotebookRunProgress::Stopped)
        {
            let reason = format!("Background cell {id} failed, stopped or was replaced");
            self.stop(cells, reason, false);
            return None;
        }
        if let Some(run) = *foreground {
            match progress(run) {
                NotebookRunProgress::Waiting => return None,
                NotebookRunProgress::Stopped => {
                    *self = Self::Stopped("Cell failed, stopped or was replaced".into());
                    return None;
                }
                NotebookRunProgress::Background => background.push(run),
                NotebookRunProgress::Complete => {}
            }
            *foreground = None;
        }
        let Some((id, source)) = queue.pop_front() else {
            *self = Self::Complete;
            return None;
        };
        let index = cells
            .iter()
            .position(|cell| cell.cell_uuid == id && !cell.markdown && cell.source == source);
        if index.is_none() {
            *self = Self::Stopped("A queued cell changed or was removed".into());
        }
        index
    }
}
