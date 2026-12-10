use super::AppWorkId;
use std::time::Instant;
use tokio::task::Id;

/// A display snapshot of an admitted background job.
#[derive(Debug, Clone)]
pub struct ActiveAppWork {
    pub id: Id,
    pub work_id: AppWorkId,
    pub description: String,
    pub started_at: Instant,
    pub cancel_requested: bool,
}
