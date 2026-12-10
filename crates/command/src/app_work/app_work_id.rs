use std::fmt::Display;
use std::fmt::Formatter;
use std::str::FromStr;
use uuid::Uuid;

/// Unique correlation identifier for one background job admitted to [`super::AppWorkTracker`].
///
/// Recorded on the job's `background_work` tracing span as `work_id` so UI views
/// can filter logs emitted anywhere inside that job or its child spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AppWorkId(Uuid);

impl Default for AppWorkId {
    fn default() -> Self {
        Self::new()
    }
}

impl AppWorkId {
    /// Generate a fresh random identifier for a newly admitted background job.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Return the underlying UUID value.
    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl From<Uuid> for AppWorkId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl FromStr for AppWorkId {
    type Err = uuid::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Uuid::parse_str(s).map(Self)
    }
}

impl Display for AppWorkId {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
