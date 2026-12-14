use crate::StreamHistory;
use crate::stream_log::StreamLog;
use std::sync::Arc;
use tokio::sync::watch;

/// Each cursor advances independently. Reading is cancellation safe.
pub struct StreamCursor<T> {
    history: Arc<StreamHistory<T>>,
    updates: watch::Receiver<StreamLog<T>>,
    batch: usize,
    offset: usize,
}

impl<T> StreamCursor<T> {
    pub(crate) fn at(history: Arc<StreamHistory<T>>, batch: usize) -> Self {
        Self {
            updates: history.log.clone(),
            history,
            batch,
            offset: 0,
        }
    }

    pub fn history(&self) -> &StreamHistory<T> {
        &self.history
    }

    pub async fn next(&mut self) -> Option<Arc<T>> {
        loop {
            {
                let log = self.updates.borrow_and_update();
                if let Some(batch) = log.batches.get(self.batch) {
                    let row = batch.values[self.offset].clone();
                    self.offset += 1;
                    if self.offset == batch.values.len() {
                        self.batch += 1;
                        self.offset = 0;
                    }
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
