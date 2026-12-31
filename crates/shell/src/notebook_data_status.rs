use crate::NotebookCellId;
use crate::notebook_local_data::NotebookLocalData;
use std::collections::BTreeSet;

/// Saved entries on this machine, independent of live results and roaming preferences.
#[derive(Clone, Debug, Default)]
pub struct NotebookDataStatus {
    pub generation: u64,
    pub bytes: u64,
    pub cells: BTreeSet<NotebookCellId>,
    pub variables: BTreeSet<String>,
}

impl NotebookDataStatus {
    pub(crate) fn read(data: &NotebookLocalData, bytes: u64) -> Self {
        Self {
            generation: data.generation,
            bytes,
            cells: data
                .cells
                .values()
                .filter_map(|binding| binding.writer)
                .collect(),
            variables: data.variables.keys().cloned().collect(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.variables.is_empty()
    }
}
