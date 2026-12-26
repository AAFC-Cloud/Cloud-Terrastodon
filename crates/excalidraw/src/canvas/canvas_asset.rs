use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::canvas_asset_payload::CanvasAssetPayload;
use super::canvas_asset_record::CanvasAssetRecord;
use super::canvas_portable_json::CanvasPortableJson;
use super::canvas_publish::publish_when_ready;
use super::canvas_record::CanvasRecord;
use crate::interactive_scene_fields::SceneFieldViews;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::retain_fields;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use base64::Engine;
use base64::alphabet;
use base64::engine::DecodePaddingMode;
use base64::engine::GeneralPurpose;
use base64::engine::GeneralPurposeConfig;
use base64::engine::general_purpose::STANDARD;
use eyre::Context;
use eyre::Report;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use teamy_cancellation::CancellationScope;

/// Original encoded bytes live outside revisions. The asset metadata retains
/// file IDs, creation time and unknown fields, including unsupported data URLs.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(proxy = CanvasAssetRecord)]
pub struct CanvasAsset {
    // A dataURL may be inline in older metadata or external, never both.
    // Restrict updates to ID remapping and construction at the wire boundary.
    metadata: CanvasRecord,
    payload: Option<CanvasAssetPayload>,
    /// Optional sizing hint for thumbnail layout. Only CT revisions keep
    /// it. Crop, rendering and export verify the actual source independently.
    pub raster_size: Option<[u32; 2]>,
}

impl CanvasAsset {
    pub fn digest(&self) -> Option<&CanvasAssetDigest> {
        match &self.payload {
            Some(CanvasAssetPayload::Base64 { digest, .. }) => Some(digest),
            _ => None,
        }
    }

    fn encoded_mime(&self) -> Option<&str> {
        match &self.payload {
            Some(CanvasAssetPayload::Base64 { prefix, .. }) => Self::image_prefix(prefix),
            _ => None,
        }
    }

    pub fn is_svg(&self) -> bool {
        self.encoded_mime()
            .is_some_and(|mime| mime.eq_ignore_ascii_case(CanvasImageMime::Svg.as_str()))
    }

    pub fn mime_type(&self) -> Option<CanvasImageMime> {
        if let Some(mime) = self.encoded_mime() {
            return CanvasImageMime::supported(mime);
        }
        string(&self.metadata, "mimeType")
            .as_deref()
            .and_then(CanvasImageMime::supported)
    }

    pub(super) fn remap_id(&mut self, id: &str) -> Result<()> {
        set(self.metadata.make_mut(), "id", &id)
    }

    pub(super) fn extract(
        mut metadata: SceneFieldViews<'_>,
        input: &CanvasPortableJson<'_>,
        assets: &CanvasAssets,
        scope: Option<&CancellationScope>,
    ) -> Result<Self> {
        // Unknown representations (including null) stay in the original
        // record. Ordinary base64 has no escapes and can use its input slice.
        let raw = if metadata
            .get("dataURL")
            .is_some_and(|v| v.as_str().starts_with('"'))
        {
            metadata.remove("dataURL")
        } else {
            None
        };
        let metadata = CanvasRecord::from(retain_fields(metadata));
        let Some(raw) = raw else {
            return Ok(Self {
                metadata,
                payload: None,
                raster_size: None,
            });
        };
        let url = input.data_url(raw.as_str(), scope)?;
        let (prefix, payload) = url
            .split_once(',')
            .map_or((url.as_ref(), None), |(p, data)| (p, Some(data)));
        let store = |bytes: &[u8]| {
            publish_when_ready(scope, "Saving a canvas original", || assets.store(bytes))
        };
        let (payload, raster_size) = if Self::is_base64_image(prefix) {
            let payload = payload.ok_or_else(|| eyre::eyre!("Missing base64 image payload"))?;
            let bytes = decode_image(payload)?;
            // The bytes are already in hand. A header that cannot be read
            // must not prevent retaining an unsupported or damaged original.
            let hint = CanvasRaster::encoded_size(&bytes).ok();
            (
                CanvasAssetPayload::Base64 {
                    prefix: prefix.to_owned(),
                    digest: store(&bytes)?,
                },
                hint,
            )
        } else {
            // For example, percent-encoded SVG. Never fetch or execute a
            // URI. Even an unsupported value can be a multi-megabyte string.
            (
                CanvasAssetPayload::OpaqueDataUrl(store(url.as_bytes())?),
                None,
            )
        };
        Ok(Self {
            metadata,
            payload: Some(payload),
            raster_size,
        })
    }

    pub(super) fn is_base64_image(prefix: &str) -> bool {
        Self::image_prefix(prefix).is_some()
            && !prefix.contains(',')
            && prefix
                .rsplit(';')
                .next()
                .is_some_and(|tag| tag.eq_ignore_ascii_case("base64"))
    }

    fn image_prefix(prefix: &str) -> Option<&str> {
        let (scheme, tail) = prefix.split_once(':')?;
        let mime = tail.split(';').next()?;
        (scheme.eq_ignore_ascii_case("data")
            && mime.split_once('/')?.0.eq_ignore_ascii_case("image"))
        .then_some(mime)
    }

    pub(super) fn new(id: &str, digest: CanvasAssetDigest, mime: CanvasImageMime) -> Result<Self> {
        let mut metadata = SceneFields::new();
        set(&mut metadata, "id", &id)?;
        set(&mut metadata, "created", &Timestamp::now().as_millisecond())?;
        set(&mut metadata, "mimeType", &mime)?;
        Ok(Self {
            metadata: metadata.into(),
            raster_size: None,
            payload: Some(CanvasAssetPayload::Base64 {
                prefix: format!("data:{mime};base64"),
                digest,
            }),
        })
    }

    pub(super) fn portable(&self, assets: &CanvasAssets) -> Result<SceneFields> {
        let mut fields = (*self.metadata).clone();
        match &self.payload {
            Some(CanvasAssetPayload::Base64 { prefix, digest }) => {
                let bytes = assets.read(digest)?;
                let mut url = format!("{prefix},");
                STANDARD.encode_string(bytes, &mut url);
                set(&mut fields, "dataURL", &url)?;
            }
            Some(CanvasAssetPayload::OpaqueDataUrl(digest)) => {
                let url = String::from_utf8(assets.read(digest)?)?;
                set(&mut fields, "dataURL", &url)?;
            }
            None => {}
        }
        Ok(fields)
    }
}

impl TryFrom<CanvasAssetRecord> for CanvasAsset {
    type Error = Report;

    fn try_from(record: CanvasAssetRecord) -> Result<Self> {
        let payload = match (record.prefix, record.digest, record.opaque_data_url) {
            (None, None, None) => None,
            (None, None, Some(digest)) => Some(CanvasAssetPayload::OpaqueDataUrl(digest)),
            (Some(prefix), Some(digest), None) if Self::is_base64_image(&prefix) => {
                Some(CanvasAssetPayload::Base64 { prefix, digest })
            }
            _ => {
                bail!("Incomplete or conflicting canvas image data");
            }
        };
        ensure!(
            payload.is_none() || !record.metadata.contains_key("dataURL"),
            "Conflicting inline and external canvas image data"
        );
        Ok(Self {
            metadata: record.metadata,
            raster_size: record.raster_size,
            payload,
        })
    }
}

impl From<&CanvasAsset> for CanvasAssetRecord {
    fn from(asset: &CanvasAsset) -> Self {
        let (prefix, digest, opaque_data_url) = match &asset.payload {
            Some(CanvasAssetPayload::Base64 { prefix, digest }) => {
                (Some(prefix.clone()), Some(*digest), None)
            }
            Some(CanvasAssetPayload::OpaqueDataUrl(digest)) => (None, None, Some(*digest)),
            None => (None, None, None),
        };
        Self {
            metadata: asset.metadata.clone(),
            raster_size: asset.raster_size,
            prefix,
            digest,
            opaque_data_url,
        }
    }
}

/// Accept ordinary base64 with or without padding and ASCII whitespace.
/// Fast path for upstream files avoids copying the large encoded string.
fn decode_image(encoded: &str) -> Result<Vec<u8>> {
    const DECODER: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let decoded = match DECODER.decode(encoded) {
        Ok(bytes) => bytes,
        Err(_) if encoded.bytes().any(|b| b.is_ascii_whitespace()) => {
            let compact = encoded
                .bytes()
                .filter(|b| !b.is_ascii_whitespace())
                .collect::<Vec<_>>();
            DECODER.decode(compact).wrap_err("Invalid base64 image")?
        }
        Err(e) => return Err(e).wrap_err("Invalid base64 image"),
    };
    ensure!(!decoded.is_empty(), "Empty base64 image");
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasAction;
    use crate::CanvasDocument;
    use crate::CanvasImage;
    use crate::CanvasRaster;
    use crate::CanvasScene;
    use crate::CanvasStore;
    use std::collections::BTreeMap;
    use std::fs;
    use std::ptr;

    #[test]
    fn wrapped_base64_preserves_the_original_bytes_and_opaque_urls_stay_out_of_revisions()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let assets = CanvasStore::new(dir.path().to_owned()).assets();
        let png = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let encoded = STANDARD.encode(png);
        let mut input = SceneFields::new();
        let unpadded = encoded.trim_end_matches('=');
        let data = format!(
            "DATA:image/png;BASE64,{}\n \t{}",
            &unpadded[..30],
            &unpadded[30..]
        );
        set(&mut input, "dataURL", &data)?;
        set(&mut input, "future", &u64::MAX)?;
        let mut opaque = SceneFields::new();
        let untouched = format!(
            "data:image/svg+xml,%3Csvg%3E{}%3C/svg%3E",
            "z".repeat(250_000)
        );
        set(&mut opaque, "dataURL", &untouched)?;
        let mut scene = CanvasScene::blank()?;
        scene.had_files = false;
        let records = BTreeMap::from([("wrapped", input), ("other", opaque)]);
        set(&mut scene.header, "files", &records)?;
        let imported = CanvasScene::import_excalidraw(&scene.excalidraw_json(&assets)?, &assets)?;
        let archived = facet_json::to_string(&imported)?;
        assert!(!archived.contains(&encoded[30..60]));
        assert!(!archived.contains(&untouched[50..100]));
        let restored: CanvasScene = facet_json::from_str(&archived)?;
        let file = restored.asset("wrapped").unwrap();
        assert_eq!(assets.read(file.digest().unwrap())?, png);
        let fields = file.portable(&assets)?;
        let (pixels, _) = CanvasRaster::decode(png)?;
        assert_eq!(file.raster_size, Some(pixels.size()));
        assert!(!fields.contains_key("raster_size"));
        assert_eq!(fields["future"].as_str(), u64::MAX.to_string());
        assert_eq!(
            string(&fields, "dataURL"),
            Some(format!("DATA:image/png;BASE64,{encoded}"))
        );
        let other = restored.asset("other").unwrap();
        assert!(other.digest().is_none());
        assert_eq!(
            string(&other.portable(&assets)?, "dataURL"),
            Some(untouched)
        );
        let exported = restored.excalidraw_json(&assets)?;
        assert_eq!(
            CanvasScene::import_excalidraw(&exported, &assets)?,
            imported
        );
        Ok(())
    }

    #[test]
    fn malformed_image_fails_before_publishing_and_preserves_the_source() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("profile"));
        let path = dir.path().join("encoded.excalidraw");
        for bad in [
            "data:image/png;base64",
            "data:image/png;base64,b!d payload",
            "data:image/png;base64,",
        ] {
            let mut file = SceneFields::new();
            set(&mut file, "dataURL", &bad)?;
            let mut scene = CanvasScene::blank()?;
            scene.had_files = false;
            set(
                &mut scene.header,
                "files",
                &BTreeMap::from([("screenshot", file)]),
            )?;
            let raw = scene.excalidraw_json(&store.assets())?;
            fs::write(&path, &raw)?;
            let error = store.import(&path).unwrap_err();
            let report = format!("{error:#}");
            assert!(
                report.contains("screenshot") && report.contains("base64"),
                "{report}"
            );
            assert!(store.list()?.documents.is_empty());
            assert_eq!(fs::read_to_string(&path)?, raw);
        }
        Ok(())
    }

    #[test]
    fn incremental_placement_matches_reopening_and_shares_unchanged_bytes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let assets = CanvasStore::new(dir.path().to_owned()).assets();
        let image = CanvasImage::paste(&assets, &CanvasRaster::from_rgba(2, 1, vec![55; 8])?)?;
        let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
        for x in [5., -16., 108.] {
            let before = doc;
            doc = image.place(&before, [x, 0.], None)?;
            let shared = |a: &SceneFields, b: &SceneFields| ptr::eq(a, b);
            for (previous, now) in before.scene().elements.iter().zip(&doc.scene().elements) {
                assert!(shared(previous, now), "Pasting copied a previous element");
            }
            for (id, previous) in &before.scene().files {
                let now = &doc.scene().files[id];
                assert!(
                    shared(&previous.metadata, &now.metadata),
                    "Pasting copied original image metadata"
                );
            }
            let reopened = CanvasDocument::open(doc.scene().clone())?;
            assert_eq!(reopened.drawing(), doc.drawing());
        }
        assert_eq!(doc.scene().files.len(), 1);
        let saved = facet_json::to_string(doc.scene())?;
        let moved = doc.apply(&[CanvasAction::Move { delta: [10., 5.] }])?;
        assert_eq!(saved, facet_json::to_string(doc.scene())?);
        assert_ne!(moved.scene().elements[2], doc.scene().elements[2]);
        let before: &SceneFields = &doc.scene().elements[0];
        let after: &SceneFields = &moved.scene().elements[0];
        assert!(
            ptr::eq(before, after),
            "Moving an image copied an unrelated record"
        );
        let record = doc
            .scene()
            .files
            .values()
            .next()
            .unwrap()
            .portable(&assets)?;
        assert_eq!(string(&record, "mimeType").as_deref(), Some("image/png"));
        assert!(
            string(&record, "dataURL")
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        Ok(())
    }
}
