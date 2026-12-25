use super::canvas_source_bytes::read_bytes;
use crate::interactive_scene_fields::SceneFields;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eyre::Context;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use teamy_cancellation::CancellationScope;

const MIME: &str = "application/vnd.excalidraw+json";
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

// Compressed metadata is untrusted and may inflate to many orders of magnitude
// larger than the carrier. This safety budget is for decompression only. The
// native library and plain Excalidraw files have no screenshot count limit.
const INFLATE_BUDGET: u64 = 512 * 1024 * 1024;

/// Excalidraw's [binary string envelope](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/data/encode.ts).
/// JavaScript represents each byte as the Unicode scalar with the same value.
#[derive(Facet)]
pub struct EmbeddedScene {
    #[facet(default)]
    version: Option<String>,
    encoding: String,
    compressed: bool,
    encoded: String,
}

impl EmbeddedScene {
    fn encode(scene: &str) -> Result<Vec<u8>> {
        ensure!(
            scene.len() as u64 <= INFLATE_BUDGET,
            "Scene exceeds the compressed metadata budget. Export a standalone .excalidraw file."
        );
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(scene.as_bytes())?;
        let envelope = Self {
            version: Some("1".into()),
            encoding: "bstring".into(),
            compressed: true,
            encoded: latin1(&encoder.finish()?),
        };
        bytes(&facet_json::to_string(&envelope)?)
    }

    fn decode(text: String, scope: Option<&CancellationScope>) -> Result<String> {
        let fields: SceneFields =
            facet_json::from_str(&text).wrap_err("Reading embedded scene envelope")?;
        if !fields.contains_key("encoded") {
            // Legacy files carry JSON directly. The scene reader still checks
            // the discriminator and elements before accepting a document.
            return Ok(text);
        }
        if let Some(scope) = scope {
            scope.bail_if_cancelled()?;
        }
        let data: Self = facet_json::from_str(&text)?;
        ensure!(
            data.encoding == "bstring",
            "Unknown Excalidraw metadata encoding"
        );
        ensure!(
            matches!(data.version.as_deref(), None | Some("1")),
            "Unsupported Excalidraw metadata version"
        );
        let payload = bytes(&data.encoded)?;
        if !data.compressed {
            return Ok(String::from_utf8(payload)?);
        }
        Self::inflate(&payload, INFLATE_BUDGET, scope)
    }

    fn inflate(payload: &[u8], budget: u64, scope: Option<&CancellationScope>) -> Result<String> {
        // Check the byte limit first. The extra byte that detects overflow
        // may be only part of a UTF-8 code point.
        let scene = read_bytes(
            ZlibDecoder::new(payload).take(budget.saturating_add(1)),
            scope,
        )
        .wrap_err("Inflating Excalidraw scene")?;
        ensure!(
            scene.len() as u64 <= budget,
            "Embedded scene exceeds the decompression safety budget"
        );
        String::from_utf8(scene).wrap_err("Decoding embedded Excalidraw scene as UTF-8")
    }

    /// Skip image data in place. In particular discovery never needs to decode
    /// pixels or allocate a chunk based on an unchecked length from the file.
    pub fn from_png(reader: impl Read + Seek) -> Result<Option<String>> {
        Self::read_png(reader, None)
    }

    pub(super) fn read_png(
        mut reader: impl Read + Seek,
        scope: Option<&CancellationScope>,
    ) -> Result<Option<String>> {
        let mut signature = [0_u8; 8];
        reader.read_exact(&mut signature)?;
        ensure!(signature == PNG_SIGNATURE, "Invalid PNG signature");
        let end = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(8))?;
        let mut first = true;
        let mut scene = None;
        loop {
            if let Some(scope) = scope {
                scope.bail_if_cancelled()?;
            }
            let mut header = [0_u8; 8];
            reader
                .read_exact(&mut header)
                .wrap_err("Reading PNG chunk header")?;
            let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as u64;
            let kind = &header[4..8];
            ensure!(
                !first || (kind == b"IHDR" && length == 13),
                "Missing PNG header"
            );
            first = false;
            let next = reader
                .stream_position()?
                .checked_add(length + 4)
                .ok_or_else(|| eyre!("Invalid PNG length"))?;
            ensure!(next <= end, "Truncated PNG chunk");
            if kind == b"IEND" {
                ensure!(length == 0, "Invalid PNG end");
                return Ok(scene);
            }
            if kind == b"tEXt" && length > MIME.len() as u64 {
                let mut keyword = [0_u8; MIME.len() + 1];
                reader.read_exact(&mut keyword)?;
                if keyword.starts_with(MIME.as_bytes()) && keyword[MIME.len()] == 0 {
                    ensure!(scene.is_none(), "Ambiguous PNG contains multiple drawings");
                    let payload =
                        read_bytes(reader.by_ref().take(length - keyword.len() as u64), scope)?;
                    let mut checksum = [0; 4];
                    reader.read_exact(&mut checksum)?;
                    let mut crc = crc32fast::Hasher::new();
                    crc.update(kind);
                    crc.update(&keyword);
                    crc.update(&payload);
                    ensure!(
                        crc.finalize() == u32::from_be_bytes(checksum),
                        "Damaged Excalidraw metadata"
                    );
                    scene = Some(Self::decode(latin1(&payload), scope)?);
                }
            }
            reader.seek(SeekFrom::Start(next))?;
        }
    }

    pub(super) fn png_metadata(scene: &str) -> Result<(String, String)> {
        Ok((MIME.to_owned(), latin1(&Self::encode(scene)?)))
    }

    /// Insert the same tEXt chunk used by upstream immediately before IEND.
    pub fn attach_png(png: &mut Vec<u8>, scene: &str) -> Result<()> {
        ensure!(
            png.starts_with(PNG_SIGNATURE) && png.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82"),
            "Expected a complete PNG"
        );
        let payload = Self::encode(scene)?;
        let length = u32::try_from(MIME.len() + 1 + payload.len())?;
        png.truncate(png.len() - 12);
        png.extend(length.to_be_bytes());
        let start = png.len();
        png.extend(b"tEXt");
        png.extend(MIME.as_bytes());
        png.push(0);
        png.extend(payload);
        png.extend(crc32fast::hash(&png[start..]).to_be_bytes());
        png.extend(b"\0\0\0\0IEND\xaeB\x60\x82");
        Ok(())
    }

    pub fn from_svg(svg: &str) -> Result<Option<String>> {
        Self::read_svg(svg, None)
    }

    pub(super) fn read_svg(svg: &str, scope: Option<&CancellationScope>) -> Result<Option<String>> {
        if !svg.contains(&format!("payload-type:{MIME}")) {
            return Ok(None);
        }
        ensure!(
            svg.contains("<svg") && svg.contains("</svg>"),
            "Missing SVG root"
        );
        let (prefix, rest) = svg
            .split_once("<!-- payload-start -->")
            .ok_or_else(|| eyre!("Missing SVG scene start"))?;
        let (payload, tail) = rest
            .split_once("<!-- payload-end -->")
            .ok_or_else(|| eyre!("Missing SVG scene end"))?;
        ensure!(
            !tail.contains("<!-- payload-start -->"),
            "Ambiguous SVG contains multiple drawings"
        );
        if let Some(scope) = scope {
            scope.bail_if_cancelled()?;
        }
        let raw = STANDARD
            .decode(payload.trim())
            .wrap_err("Invalid SVG scene payload")?;
        let version = prefix
            .split_once("payload-version:")
            .and_then(|(_, s)| s.split_once("-->"))
            .map(|(s, _)| s.trim());
        let text = match version {
            None | Some("1") => String::from_utf8(raw)?,
            Some("2") => latin1(&raw),
            _ => {
                bail!("Unsupported SVG scene version");
            }
        };
        Self::decode(text, scope).map(Some)
    }

    pub fn svg_metadata(scene: &str) -> Result<String> {
        let payload = STANDARD.encode(Self::encode(scene)?);
        Ok(format!(
            "<!-- svg-source:excalidraw --><metadata><!-- payload-type:{MIME} --><!-- payload-version:2 --><!-- payload-start -->{payload}<!-- payload-end --></metadata>"
        ))
    }
}

fn latin1(data: &[u8]) -> String {
    data.iter().copied().map(char::from).collect()
}

fn bytes(text: &str) -> Result<Vec<u8>> {
    text.chars()
        .map(|c| u8::try_from(c).wrap_err("Non-byte character in Excalidraw binary string"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ExcalidrawInteractiveDocument;
    use crate::interactive_scene_fields::text;
    use std::io::Cursor;

    const PLAIN: &[u8] = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");

    #[test]
    fn upstream_legacy_and_compressed_carriers_open_as_the_same_drawing() -> Result<()> {
        for (png, svg) in [
            (
                include_bytes!("../../tests/fixtures/excalidraw/test_embedded_v1.png").as_slice(),
                include_str!("../../tests/fixtures/excalidraw/test_embedded_v1.svg"),
            ),
            (
                include_bytes!("../../tests/fixtures/excalidraw/smiley_embedded_v2.png").as_slice(),
                include_str!("../../tests/fixtures/excalidraw/smiley_embedded_v2.svg"),
            ),
        ] {
            let png = ExcalidrawInteractiveDocument::from_json(
                &EmbeddedScene::from_png(Cursor::new(png))?.unwrap(),
            )?;
            let svg =
                ExcalidrawInteractiveDocument::from_json(&EmbeddedScene::from_svg(svg)?.unwrap())?;
            let label = text(&png.elements()[0]).unwrap();
            assert!(!label.is_empty());
            assert_eq!(Some(label), text(&svg.elements()[0]));
        }
        Ok(())
    }

    #[test]
    fn inflate_checks_the_byte_budget_before_converting_split_unicode() -> Result<()> {
        let text = "a🚀";
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(text.as_bytes())?;
        let payload = encoder.finish()?;
        assert_eq!(EmbeddedScene::inflate(&payload, 5, None)?, text);
        for budget in [0, 1, 2, 3, 4] {
            let err = EmbeddedScene::inflate(&payload, budget, None).unwrap_err();
            assert!(
                err.to_string().contains("decompression safety budget"),
                "{err:#}"
            );
        }
        let mut invalid = ZlibEncoder::new(Vec::new(), Compression::fast());
        invalid.write_all(&[0xff])?;
        let err = EmbeddedScene::inflate(&invalid.finish()?, 1, None).unwrap_err();
        assert!(err.downcast_ref::<std::string::FromUtf8Error>().is_some());
        Ok(())
    }

    #[test]
    fn embedded_readers_preserve_cancellation_through_inflate_context() -> Result<()> {
        use teamy_cancellation::CancellationError;
        use teamy_cancellation::CancellationToken;

        let json = ExcalidrawInteractiveDocument::demo()?.to_json()?;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(json.as_bytes())?;
        let payload = encoder.finish()?;
        let svg = format!("<svg>{}</svg>", EmbeddedScene::svg_metadata(&json)?);
        CancellationToken::new().with_scope(|scope| {
            scope.request_cancel("Stop loading this drawing");
            for err in [
                EmbeddedScene::read_png(Cursor::new(PLAIN), Some(&scope)).unwrap_err(),
                EmbeddedScene::read_svg(&svg, Some(&scope)).unwrap_err(),
                EmbeddedScene::inflate(&payload, INFLATE_BUDGET, Some(&scope)).unwrap_err(),
            ] {
                assert!(err.downcast_ref::<CancellationError>().is_some(), "{err:#}");
            }
            Ok(())
        })
    }

    #[test]
    fn metadata_is_required_and_integrity_checked() -> Result<()> {
        assert!(EmbeddedScene::from_png(Cursor::new(PLAIN))?.is_none());
        assert!(EmbeddedScene::from_svg("<svg/>")?.is_none());
        assert!(EmbeddedScene::from_png(Cursor::new(&PLAIN[..30])).is_err());
        let mut png = PLAIN.to_vec();
        let mut document = ExcalidrawInteractiveDocument::demo()?;
        // Force multiple inflate reads with a multibyte label.
        let label = "Écran 🚀".repeat(16_384);
        crate::interactive_scene_fields::set(&mut document.elements_mut()[0], "text", &label)?;
        let json = document.to_json()?;
        assert!(json.len() > 2 * super::super::canvas_source_bytes::READ_SIZE);
        EmbeddedScene::attach_png(&mut png, &json)?;
        assert_eq!(
            EmbeddedScene::from_png(Cursor::new(&png))?.as_deref(),
            Some(json.as_str())
        );
        let svg = format!("<svg>{}</svg>", EmbeddedScene::svg_metadata(&json)?);
        assert_eq!(
            EmbeddedScene::from_svg(&svg)?.as_deref(),
            Some(json.as_str())
        );
        let last = png.len() - 17;
        png[last] ^= 1;
        assert!(EmbeddedScene::from_png(Cursor::new(png)).is_err());
        Ok(())
    }
}
