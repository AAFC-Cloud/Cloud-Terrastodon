use std::path::Path;
use std::time::Instant;

/// Cumulative counts for the current pass. Hashing a copy is separate from
/// copying it so the displayed transfer speed only measures actual writes.
#[derive(Clone, Debug)]
pub struct AddProgress {
    pub phase: &'static str,
    pub started: Instant,
    pub file: String,
    pub bytes: u64,
    pub total_bytes: u64,
    pub files: usize,
    pub total_files: usize,
}

impl AddProgress {
    pub(crate) fn new(phase: &'static str) -> Self {
        Self {
            phase,
            started: Instant::now(),
            file: String::new(),
            bytes: 0,
            total_bytes: 0,
            files: 0,
            total_files: 0,
        }
    }
    pub(crate) fn include(&mut self, path: &Path) -> eyre::Result<()> {
        self.total_bytes = self
            .total_bytes
            .checked_add(path.metadata()?.len())
            .ok_or_else(|| eyre::eyre!("bundle size overflow"))?;
        self.total_files += 1;
        Ok(())
    }
    pub(crate) fn update(&mut self, file: &str, bytes: u64, complete: bool) {
        if self.file != file {
            self.file = file.to_owned();
        }
        self.bytes += bytes;
        self.files += usize::from(complete);
    }
}
