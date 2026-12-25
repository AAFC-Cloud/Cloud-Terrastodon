use super::canvas_source_bytes::READ_SIZE;
use blake3::Hash;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use std::fs::File;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use teamy_cancellation::CancellationScope;

/// The bytes inside one unescaped JSON string on the original open file.
/// Check the second read against the first, even if the length is unchanged.
pub(super) struct CanvasDataUrlSpan {
    start: u64,
    length: usize,
    hash: Hash,
}

impl CanvasDataUrlSpan {
    pub fn new(start: u64, url: &str) -> Self {
        Self {
            start,
            length: url.len(),
            hash: blake3::hash(url.as_bytes()),
        }
    }

    pub fn read(&self, mut file: &File, scope: Option<&CancellationScope>) -> Result<String> {
        file.seek(SeekFrom::Start(self.start))?;
        let mut bytes = vec![0; self.length];
        for part in bytes.chunks_mut(READ_SIZE) {
            if let Some(scope) = scope {
                scope.bail_if_cancelled()?;
            }
            file.read_exact(part)
                .wrap_err("Reading the original image data URL")?;
        }
        ensure!(
            blake3::hash(&bytes) == self.hash,
            "Image data changed while reading the drawing. Retry the operation."
        );
        Ok(String::from_utf8(bytes)?)
    }
}
