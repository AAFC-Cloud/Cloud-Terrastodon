use crate::NotebookCellDisclosure;
use crate::NotebookCellId;
use crate::NotebookCellResult;
use crate::NotebookId;
use crate::NotebookRevision;
use cloud_terrastodon_ctmp::digest;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::RwLock;

type Key = (NotebookId, NotebookCellId, Option<NotebookRevision>);
type Entry = (String, Arc<NotebookCellResult>);

/// A shell session retains full results in memory. Automatic evaluations replace
/// only the latest value and never manufacture an execution revision.
#[derive(Default)]
pub struct NotebookSessionOutputs {
    results: RwLock<HashMap<Key, Entry>>,
    private_cells: RwLock<HashSet<(NotebookId, NotebookCellId)>>,
}

impl NotebookSessionOutputs {
    /// A live revocation takes effect before the event log catches up. A grant
    /// still needs the persisted disclosure check in the command handler.
    pub fn set_disclosure(
        &self,
        notebook: NotebookId,
        cell: NotebookCellId,
        disclosure: NotebookCellDisclosure,
    ) {
        let mut private = self
            .private_cells
            .write()
            .unwrap_or_else(|e| e.into_inner());
        if disclosure.allows_agent_read() {
            private.remove(&(notebook, cell));
        } else {
            private.insert((notebook, cell));
        }
    }

    pub fn allows_agent_read(&self, notebook: NotebookId, cell: NotebookCellId) -> bool {
        !self
            .private_cells
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&(notebook, cell))
    }

    pub fn record(
        &self,
        notebook: NotebookId,
        cell: NotebookCellId,
        revision: Option<NotebookRevision>,
        source: &str,
        outcome: NotebookCellResult,
    ) {
        let outcome = (digest(source.as_bytes()), Arc::new(outcome));
        let mut results = self.results.write().unwrap_or_else(|e| e.into_inner());
        if revision.is_some() {
            results.insert((notebook, cell, revision), outcome.clone());
        }
        results.insert((notebook, cell, None), outcome);
    }

    pub fn get(
        &self,
        notebook: NotebookId,
        cell: NotebookCellId,
        revision: Option<NotebookRevision>,
        expected_source: Option<&str>,
    ) -> Option<Arc<NotebookCellResult>> {
        self.results
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(notebook, cell, revision))
            .filter(|(hash, _)| {
                expected_source.is_none_or(|source| digest(source.as_bytes()) == *hash)
            })
            .map(|(_, outcome)| outcome.clone())
    }

    pub fn clear_cell(&self, notebook: NotebookId, cell: NotebookCellId) {
        self.results
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(notebook, cell, None));
    }
}
