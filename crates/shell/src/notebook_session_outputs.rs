use crate::NotebookCellId;
use crate::NotebookRevision;
use cloud_terrastodon_app::CliOutput;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::RwLock;

/// In-memory per-session storage for full typed Facet Notebook cell outputs.
///
/// Heavy outputs intentionally stay out of the append-only NDJSON disk log;
/// this store indexes live session outputs by `(NotebookCellId, NotebookRevision)`
/// and latest revision per cell.
#[derive(Clone, Default)]
pub struct NotebookSessionOutputs {
    by_revision: Arc<RwLock<HashMap<(NotebookCellId, NotebookRevision), CliOutput>>>,
    latest_by_cell: Arc<RwLock<HashMap<NotebookCellId, (NotebookRevision, CliOutput)>>>,
}

impl NotebookSessionOutputs {
    pub fn record(&self, cell_id: NotebookCellId, revision: NotebookRevision, output: CliOutput) {
        if let Ok(mut guard) = self.by_revision.write() {
            guard.insert((cell_id, revision), output.clone_value());
        }
        if let Ok(mut guard) = self.latest_by_cell.write() {
            guard.insert(cell_id, (revision, output));
        }
    }

    pub fn get(
        &self,
        cell_id: NotebookCellId,
        revision: Option<NotebookRevision>,
    ) -> Option<CliOutput> {
        match revision {
            Some(revision) => self
                .by_revision
                .read()
                .ok()
                .and_then(|guard| guard.get(&(cell_id, revision)).map(CliOutput::clone_value)),
            None => self
                .latest_by_cell
                .read()
                .ok()
                .and_then(|guard| guard.get(&cell_id).map(|(_, output)| output.clone_value())),
        }
    }

    pub fn clear_cell(&self, cell_id: NotebookCellId) {
        if let Ok(mut guard) = self.latest_by_cell.write() {
            guard.remove(&cell_id);
        }
    }
}
