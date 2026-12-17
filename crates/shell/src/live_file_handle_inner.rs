use crate::FileTextIndex;
use std::fs::File;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
/// File lock serializes seeks, index updates, writes and revocation.
#[derive(Default)]
pub(crate) struct LiveFileHandleInner {
    pub file: Mutex<Option<File>>,
    pub index: Mutex<FileTextIndex>,
    pub write_revision: AtomicU64,
}
