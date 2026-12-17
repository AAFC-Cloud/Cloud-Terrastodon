use crate::StreamBatch;
use crate::StreamEnd;
use std::sync::Arc;

/// The writer serializes appends with the final outcome.
pub(crate) struct StreamLog<T> {
    pub capacity: usize,
    pub batches: std::collections::VecDeque<Arc<StreamBatch<T>>>,
    pub bytes: Option<(u64, u64)>,
    pub len: usize,
    pub end: Option<StreamEnd>,
}
