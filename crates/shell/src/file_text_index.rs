use eyre::Result;
use eyre::bail;
use std::fs::File;
use std::io::BufReader;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::time::SystemTime;
use teamy_cancellation::CancellationScope;
/// Bytes, Unicode scalars and completed lines at UTF-8 boundaries.
/// External same-size edits may share an mtime on FAT or network volumes.
/// Reopen or pass --no-index-cache to bypass those checkpoints.
#[derive(Default)]
pub struct FileTextIndex {
    key: Option<(u64, SystemTime, u64)>,
    checkpoints: Vec<(u64, usize, usize)>,
}
impl FileTextIndex {
    pub(crate) fn refresh(&mut self, file: &File, revision: u64, bypass: bool) -> Result<()> {
        let meta = file.metadata()?;
        let key = (meta.len(), meta.modified()?, revision);
        if bypass || self.key != Some(key) {
            self.checkpoints.clear();
            self.key = Some(key);
        }
        Ok(())
    }
    pub(crate) fn slice(
        &mut self,
        file: &mut File,
        start: usize,
        length: Option<usize>,
        lines: bool,
        scope: &CancellationScope,
    ) -> Result<String> {
        let end = start.saturating_add(length.unwrap_or(usize::MAX));
        let mut output = String::new();
        if end == start {
            return Ok(output);
        }
        let i = self
            .checkpoints
            .partition_point(|&(_, chars, n)| if lines { n < start } else { chars <= start });
        let (mut offset, mut chars, mut n) = if i == 0 {
            (0, 0, 0)
        } else {
            self.checkpoints[i - 1]
        };
        file.seek(SeekFrom::Start(offset))?;
        let mut reader = BufReader::new(file);
        let mut buf = [0u8; 4];
        loop {
            let pos = if lines { n } else { chars };
            if pos >= end {
                break;
            }
            if chars.is_multiple_of(4096) {
                scope.bail_if_cancelled()?;
                if self.checkpoints.last().is_none_or(|c| c.0 < offset) {
                    self.checkpoints.push((offset, chars, n));
                }
            }
            if reader.read(&mut buf[..1])? == 0 {
                break;
            }
            let width = match buf[0] {
                0..=127 => 1,
                194..=223 => 2,
                224..=239 => 3,
                240..=244 => 4,
                _ => {
                    bail!("Invalid UTF-8 at byte {offset}");
                }
            };
            reader.read_exact(&mut buf[1..width])?;
            let scalar = std::str::from_utf8(&buf[..width])?;
            if pos >= start {
                output.push_str(scalar);
            }
            offset += width as u64;
            chars += 1;
            if buf[0] == b'\n' {
                n += 1;
            }
        }
        Ok(output)
    }
}
