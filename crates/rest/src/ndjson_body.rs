use eyre::Result;
use eyre::ensure;
use facet::Facet;
use reqwest::Response;
use std::any::type_name;
use std::borrow::Cow;

pub(crate) async fn read_ndjson<T: Facet<'static>>(
    mut response: Response,
    max_frame_bytes: usize,
    include_failed_frame: bool,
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
        on_frame(decode_ndjson_frame(
            frame,
            frame_number,
            include_failed_frame,
        )?)
    };
    while let Some(chunk) = response.chunk().await? {
        frame_ndjson_chunk(&mut pending, &chunk, max_frame_bytes, &mut decode)?;
    }
    decode(&pending)
}

fn decode_ndjson_frame<T: Facet<'static>>(
    frame: &[u8],
    frame_number: usize,
    include_failed_frame: bool,
) -> Result<T> {
    facet_json::from_slice(frame).map_err(|error| {
        let path = error
            .path()
            .map_or_else(|| "unavailable".to_owned(), ToString::to_string);
        let offset = error
            .span()
            .map_or_else(|| "unavailable".to_owned(), |span| span.offset.to_string());
        let summary = format!(
            "Could not decode NDJSON frame {frame_number} as {} ({} bytes, schema path {path}, byte offset {offset})",
            type_name::<T>(),
            frame.len()
        );
        if include_failed_frame {
            let raw_frame = match std::str::from_utf8(frame) {
                Ok(text) if !text.chars().any(char::is_control) => Cow::Borrowed(text),
                // Keep malformed bytes inspectable without sending raw control codes to a terminal.
                _ => Cow::Owned(frame.escape_ascii().to_string()),
            };
            eyre::Report::msg(format!("{summary}\nRaw frame:\n{raw_frame}"))
        } else {
            // Decoder messages can contain input values. Schema paths and spans only describe their location.
            eyre::Report::msg(summary)
        }
    })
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

    #[test]
    fn decode_reports_frame_metadata_without_echoing_values() {
        #[derive(Debug, Facet)]
        #[facet(deny_unknown_fields)]
        struct Frame {
            metrics: Vec<u64>,
        }

        let frame = br#"{"metrics":[{"private_key":"private_value"}]}"#;
        let report = format!(
            "{:?}",
            decode_ndjson_frame::<Frame>(frame, 38, false).unwrap_err()
        );
        assert!(report.contains("NDJSON frame 38"));
        assert!(report.contains(&format!("{} bytes", frame.len())));
        assert!(report.contains("schema path"));
        assert!(report.contains("byte offset"));
        assert!(!report.contains("private_key"));
        assert!(!report.contains("private_value"));
    }

    #[test]
    fn included_frame_preserves_non_utf8_bytes_as_escapes() {
        let error = decode_ndjson_frame::<u64>(b"\xff\x1b", 3, true).unwrap_err();
        assert!(error.to_string().contains("Raw frame:\n\\xff\\x1b"));
    }
}
