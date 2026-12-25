use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasImageMime;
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
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use std::borrow::Cow;

/// Original encoded bytes live outside revisions. The asset metadata retains
/// file IDs, creation time and unknown fields, including unsupported data URLs.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasAsset {
    pub(super) metadata: SceneFields,
    pub(super) prefix: Option<String>,
    pub(super) digest: Option<CanvasAssetDigest>,
    #[facet(default)]
    opaque_data_url: Option<CanvasAssetDigest>,
}

impl CanvasAsset {
    pub fn digest(&self) -> Option<&CanvasAssetDigest> {
        self.digest.as_ref()
    }

    pub fn is_svg(&self) -> bool {
        self.prefix
            .as_deref()
            .and_then(Self::image_prefix)
            .is_some_and(|mime| mime.eq_ignore_ascii_case(CanvasImageMime::Svg.as_str()))
    }

    pub fn mime_type(&self) -> Option<CanvasImageMime> {
        if let Some(mime) = self.prefix.as_deref().and_then(Self::image_prefix) {
            return CanvasImageMime::supported(mime);
        }
        string(&self.metadata, "mimeType")
            .as_deref()
            .and_then(CanvasImageMime::supported)
    }

    pub(super) fn extract(
        mut metadata: SceneFieldViews<'_>,
        assets: &CanvasAssets,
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
        let mut file = Self {
            metadata: retain_fields(metadata),
            prefix: None,
            digest: None,
            opaque_data_url: None,
        };
        let Some(raw) = raw else {
            return Ok(file);
        };
        let url: Cow<'_, str> =
            facet_json::from_str_borrowed(raw.as_str()).wrap_err("Reading image dataURL")?;
        let (prefix, payload) = url
            .split_once(',')
            .map_or((url.as_ref(), None), |(p, data)| (p, Some(data)));
        if Self::image_prefix(prefix).is_some()
            && prefix
                .rsplit(';')
                .next()
                .is_some_and(|tag| tag.eq_ignore_ascii_case("base64"))
        {
            let payload = payload.ok_or_else(|| eyre::eyre!("Missing base64 image payload"))?;
            let bytes = decode_image(payload)?;
            file.digest = Some(assets.store(&bytes)?);
            file.prefix = Some(prefix.to_owned());
        } else {
            // For example, percent-encoded SVG. Never fetch or execute a
            // URI. Even an unsupported value can be a multi-megabyte string.
            file.opaque_data_url = Some(assets.store(url.as_bytes())?);
        }
        Ok(file)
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
            metadata,
            prefix: Some(format!("data:{mime};base64")),
            digest: Some(digest),
            opaque_data_url: None,
        })
    }

    pub(super) fn portable(&self, assets: &CanvasAssets) -> Result<SceneFields> {
        let mut fields = self.metadata.clone();
        ensure!(
            self.prefix.is_some() == self.digest.is_some()
                && !(self.digest.is_some() && self.opaque_data_url.is_some()),
            "Incomplete asset metadata"
        );
        if let (Some(prefix), Some(digest)) = (&self.prefix, &self.digest) {
            let bytes = assets.read(digest)?;
            let mut url = format!("{prefix},");
            STANDARD.encode_string(bytes, &mut url);
            set(&mut fields, "dataURL", &url)?;
        } else if let Some(digest) = &self.opaque_data_url {
            let url = String::from_utf8(assets.read(digest)?)?;
            set(&mut fields, "dataURL", &url)?;
        }
        Ok(fields)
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
    use crate::CanvasDocument;
    use crate::CanvasImage;
    use crate::CanvasRaster;
    use crate::CanvasScene;
    use crate::CanvasStore;
    use std::collections::BTreeMap;
    use std::fs;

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
            doc = image.place(&doc, [x, 0.], None)?;
            let reopened = CanvasDocument::open(doc.scene().clone())?;
            assert_eq!(reopened.drawing(), doc.drawing());
        }
        assert_eq!(doc.scene().files.len(), 1);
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
