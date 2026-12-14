use jiff::Timestamp;
use std::sync::Arc;

/// One atomic append. A stream ID and logical offset identify an individual row.
pub struct StreamBatch<T> {
    pub first: usize,
    pub received_at: Timestamp,
    pub values: Box<[Arc<T>]>,
}
