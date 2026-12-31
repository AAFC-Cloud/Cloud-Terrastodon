use crate::Snapshot;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

pub(crate) type VerifiedFiles = Vec<(PathBuf, u64, SystemTime)>;

/// In-memory cache entry for [`crate::Store::snapshot_arc`], validated against
/// the raw `catalogue.json` bytes, process generation, and external file stamps.
pub(crate) struct CachedSnapshot {
    pub generation: u64,
    pub catalogue_bytes: Vec<u8>,
    pub external_stamps: Vec<(String, Option<VerifiedFiles>)>,
    pub snapshot: Arc<Snapshot>,
}
