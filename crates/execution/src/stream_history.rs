use crate::StreamBatch;
use crate::StreamCursor;
use crate::StreamEnd;
use crate::StreamWriter;
use crate::stream_log::StreamLog;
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
        Self::open_bounded(token, Self::DEFAULT_MAX_RETAINED_ITEMS)
    }
    pub const DEFAULT_MAX_RETAINED_ITEMS: usize = 4096;
    /// Logical length remains monotone. Lagging readers resume at the oldest retained item.
    pub fn open_bounded(token: CancellationToken, capacity: usize) -> (StreamWriter<T>, Arc<Self>) {
        let (sender, log) = watch::channel(StreamLog {
            bytes: None,
            capacity: capacity.max(1),
            batches: Default::default(),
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

    /// Atomically split replay from the live tail without missing intervening appends.
    pub fn replay_and_tail(self: &Arc<Self>) -> (Vec<Arc<T>>, StreamCursor<T>) {
        let log = self.log.borrow();
        (
            log.batches
                .iter()
                .flat_map(|b| b.values.iter().cloned())
                .collect(),
            StreamCursor::at(self.clone(), log.len),
        )
    }
    pub fn new_items(self: &Arc<Self>) -> StreamCursor<T> {
        StreamCursor::at(self.clone(), self.len())
    }

    pub fn batches(&self) -> Vec<Arc<StreamBatch<T>>> {
        self.log.borrow().batches.iter().cloned().collect()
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

#[tokio::test]
async fn retention_preserves_offsets() {
    let (w, h) = StreamHistory::open_bounded(CancellationToken::new(), 3);
    w.append(vec![1, 2]).unwrap();
    let mut slow = h.subscribe();
    let mut tail = h.new_items();
    w.append(vec![3, 4]).unwrap();
    assert_eq!(*slow.next().await.unwrap(), 2);
    assert_eq!(*tail.next().await.unwrap(), 3);
    w.append(vec![5, 6, 7, 8]).unwrap();
    assert_eq!(h.batches()[0].first, 5);
    assert_eq!(*tail.next().await.unwrap(), 6);
    assert_eq!(h.snapshot().len(), 3);
}
impl<T> Drop for StreamHistory<T> {
    fn drop(&mut self) {
        self.cancel();
    }
}
