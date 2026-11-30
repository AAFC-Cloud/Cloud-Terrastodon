use eyre::Result;
use eyre::ensure;
use facet::Facet;
use reqwest::Response;
use std::any::type_name;

pub(crate) async fn read_ndjson<T: Facet<'static>>(
    mut response: Response,
    max_frame_bytes: usize,
    mut on_frame: impl FnMut(T) -> Result<()>,
) -> Result<()> {
    let mut pending = Vec::new();
    let mut frame_number = 0;
    let mut decode = |frame: &[u8]| {
        let frame = frame.trim_ascii();
        if frame.is_empty() {
            return Ok(());
        }
        frame_number += 1;
        let frame = facet_json::from_slice(frame).map_err(|_| {
            // A decoder diagnostic can contain the input frame.
            eyre::eyre!(
                "Could not decode NDJSON frame {frame_number} as {}",
                type_name::<T>()
            )
        })?;
        on_frame(frame)
    };
    while let Some(chunk) = response.chunk().await? {
        frame_ndjson_chunk(&mut pending, &chunk, max_frame_bytes, &mut decode)?;
    }
    decode(&pending)
}

fn frame_ndjson_chunk(
    pending: &mut Vec<u8>,
    bytes: &[u8],
    max_frame_bytes: usize,
    mut frame: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    for part in bytes.split_inclusive(|byte| *byte == b'\n') {
        let line = part.strip_suffix(b"\n");
        let data = line.unwrap_or(part);
        ensure!(
            data.len() <= max_frame_bytes.saturating_sub(pending.len()),
            "NDJSON frame exceeds {max_frame_bytes} bytes"
        );
        if line.is_some() && pending.is_empty() {
            frame(data)?;
            continue;
        }
        pending.extend_from_slice(data);
        if line.is_some() {
            frame(pending)?;
            pending.clear();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_fragmentation_and_multiple_lines_per_chunk() -> Result<()> {
        let mut pending = Vec::new();
        let mut lines = Vec::new();
        let mut receive = |line: &[u8]| {
            lines.push(String::from_utf8(line.trim_ascii().to_vec())?);
            Ok(())
        };
        frame_ndjson_chunk(&mut pending, b"\"caf\xc3", 32, &mut receive)?;
        frame_ndjson_chunk(&mut pending, b"\xa9\"\r\n123\ntru", 32, &mut receive)?;
        assert_eq!(lines, ["\"café\"", "123"]);
        assert_eq!(pending, b"tru");
        Ok(())
    }

    #[test]
    fn limits_the_complete_frame_across_chunks() -> Result<()> {
        let mut pending = Vec::new();
        frame_ndjson_chunk(&mut pending, b"1234", 5, |_| Ok(()))?;
        let error = frame_ndjson_chunk(&mut pending, b"56\n", 5, |_| {
            eyre::bail!("oversized input was delivered");
        })
        .unwrap_err();
        assert!(error.to_string().contains("exceeds 5 bytes"));
        Ok(())
    }
}
