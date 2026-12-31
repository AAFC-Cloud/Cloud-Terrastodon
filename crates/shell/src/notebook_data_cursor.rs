use crate::NotebookDataStatus;
use std::collections::BTreeSet;

/// A single FIFO writer can build on its own commits while its UI still has
/// pending edits based on the same snapshot. Generations from other writers
/// in between those commits must not become implicitly acknowledged.
#[derive(Default)]
pub struct NotebookDataCursor {
    observed: u64,
    committed: BTreeSet<u64>,
    status: NotebookDataStatus,
}

impl NotebookDataCursor {
    pub fn new(status: NotebookDataStatus) -> Self {
        Self {
            observed: status.generation,
            committed: BTreeSet::new(),
            status,
        }
    }

    pub fn status(&self) -> &NotebookDataStatus {
        &self.status
    }

    pub(crate) fn accepts(&self, generation: u64) -> bool {
        generation <= self.observed || self.committed.contains(&generation)
    }

    pub(crate) fn committed(&mut self, status: NotebookDataStatus) {
        self.committed.insert(status.generation);
        self.status = status;
    }
}
