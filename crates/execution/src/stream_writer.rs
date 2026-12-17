use crate::StreamBatch;
use crate::StreamEnd;
use crate::stream_log::StreamLog;
use eyre::Result;
use jiff::Timestamp;
use std::sync::Arc;
use tokio::sync::watch;

/// Unique append capability. Finishing consumes it so no later writes are possible.
pub struct StreamWriter<T> {
    pub(crate) sender: watch::Sender<StreamLog<T>>,
}

impl<T> StreamWriter<T> {
    pub fn progress(&self, items: u64, bytes: u64) {
        self.sender
            .send_modify(|log| log.bytes = Some((items, bytes)));
    }
    pub fn append(&self, rows: Vec<T>) -> Result<()> {
        eyre::ensure!(!self.sender.is_closed(), "stream no longer has owners");
        let values: Box<[_]> = rows.into_iter().map(Arc::new).collect();
        if values.is_empty() {
            return Ok(());
        }
        self.sender.send_modify(move |log| {
            let first = log.len;
            log.len += values.len();
            log.batches.push_back(Arc::new(StreamBatch {
                first,
                received_at: Timestamp::now(),
                values,
            }));
            let floor = log.len.saturating_sub(log.capacity);
            while let Some(batch) = log.batches.front() {
                if batch.first >= floor {
                    break;
                }
                let skip = floor - batch.first;
                if skip < batch.values.len() {
                    let suffix = StreamBatch {
                        first: floor,
                        received_at: batch.received_at,
                        values: batch.values[skip..].to_vec().into_boxed_slice(),
                    };
                    log.batches[0] = Arc::new(suffix);
                    break;
                }
                log.batches.pop_front();
            }
        });
        Ok(())
    }

    pub fn finish(self, end: StreamEnd) {
        self.sender.send_modify(|log| log.end = Some(end));
    }
}

impl<T> Drop for StreamWriter<T> {
    fn drop(&mut self) {
        self.sender.send_if_modified(|log| {
            if log.end.is_some() {
                return false;
            }
            log.end = Some(StreamEnd::Failed(
                "Producer exited without a terminal outcome".into(),
            ));
            true
        });
    }
}
