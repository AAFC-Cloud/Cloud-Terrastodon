use crate::StreamHistory;
use crate::stream_log::StreamLog;
use std::sync::Arc;
use tokio::sync::watch;

/// Each cursor advances independently. Reading is cancellation safe.
pub struct StreamCursor<T> {
    history: Arc<StreamHistory<T>>,
    updates: watch::Receiver<StreamLog<T>>,
    offset: usize,
}

impl<T> StreamCursor<T> {
    pub(crate) fn at(history: Arc<StreamHistory<T>>, offset: usize) -> Self {
        Self {
            updates: history.log.clone(),
            history,
            offset,
        }
    }

    pub fn history(&self) -> &StreamHistory<T> {
        &self.history
    }

    pub async fn next(&mut self) -> Option<Arc<T>> {
        loop {
            {
                let log = self.updates.borrow_and_update();
                let index = log
                    .batches
                    .partition_point(|b| b.first + b.values.len() <= self.offset);
                if let Some(batch) = log.batches.get(index) {
                    self.offset = self.offset.max(batch.first);
                    let row = batch.values[self.offset - batch.first].clone();
                    self.offset += 1;
                    return Some(row);
                }
                if log.end.is_some() {
                    return None;
                }
            }
            self.updates.changed().await.ok()?;
        }
    }
}
