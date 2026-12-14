use crate::stream_log::StreamLog;
use crate::{StreamBatch, StreamCursor, StreamEnd, StreamWriter};
use std::sync::Arc;
use teamy_cancellation::CancellationToken;
use tokio::sync::watch;
use uuid::Uuid;

/// Shared reader ownership. The producer owns the sender independently.
pub struct StreamHistory<T> {
    pub(crate) id: Uuid,
    pub(crate) log: watch::Receiver<StreamLog<T>>,
    token: CancellationToken,
}

impl<T> StreamHistory<T> {
    pub fn open(token: CancellationToken) -> (StreamWriter<T>, Arc<Self>) {
        let (sender, log) = watch::channel(StreamLog {
            bytes: None,
            batches: Vec::new(),
            len: 0,
            end: None,
        });
        (
            StreamWriter { sender },
            Arc::new(Self {
                id: Uuid::new_v4(),
                log,
                token,
            }),
        )
    }

    pub fn progress(&self) -> Option<(u64, u64)> {
        self.log.borrow().bytes
    }
    pub fn id(&self) -> Uuid {
        self.id
    }
    pub fn len(&self) -> usize {
        self.log.borrow().len
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn end(&self) -> Option<StreamEnd> {
        self.log.borrow().end.clone()
    }

    pub fn subscribe(self: &Arc<Self>) -> StreamCursor<T> {
        StreamCursor::at(self.clone(), 0)
    }

    pub fn new_items(self: &Arc<Self>) -> StreamCursor<T> {
        StreamCursor::at(self.clone(), self.log.borrow().batches.len())
    }

    pub fn batches(&self) -> Vec<Arc<StreamBatch<T>>> {
        self.log.borrow().batches.clone()
    }

    pub fn snapshot(&self) -> Vec<Arc<T>> {
        self.batches()
            .iter()
            .flat_map(|b| b.values.iter().cloned())
            .collect()
    }

    pub fn cancel(&self) {
        if self.end().is_none() {
            self.token.request_cancel("Stream producer cancelled");
        }
    }
}

impl<T> Drop for StreamHistory<T> {
    fn drop(&mut self) {
        self.cancel();
    }
}
