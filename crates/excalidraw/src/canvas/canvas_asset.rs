use super::CanvasAssets;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;

/// Original encoded bytes live outside revisions. The asset metadata retains
/// file IDs, creation time and unknown fields, including unsupported data URLs.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasAsset {
    pub(super) metadata: SceneFields,
    pub(super) prefix: Option<String>,
    pub(super) digest: Option<String>,
}

impl CanvasAsset {
    pub fn digest(&self) -> Option<&str> {
        self.digest.as_deref()
    }

    pub fn is_svg(&self) -> bool {
        self.prefix
            .as_deref()
            .is_some_and(|p| p.starts_with("data:image/svg+xml;"))
    }

    pub fn mime_type(&self) -> Option<String> {
        string(&self.metadata, "mimeType")
    }

    pub(super) fn extract(mut metadata: SceneFields, assets: &CanvasAssets) -> Result<Self> {
        if let Some(url) = string(&metadata, "dataURL")
            && let Some((prefix, encoded)) = url.split_once(',')
            && prefix.starts_with("data:image/")
            && prefix.ends_with(";base64")
            && let Ok(bytes) = STANDARD.decode(encoded)
        {
            let digest = assets.store(&bytes)?;
            metadata.remove("dataURL");
            return Ok(Self {
                metadata,
                prefix: Some(prefix.into()),
                digest: Some(digest),
            });
        }
        // Preserve the original representation of unsupported image formats.
        Ok(Self {
            metadata,
            prefix: None,
            digest: None,
        })
    }

    pub(super) fn new(id: &str, digest: String, mime: &str) -> Result<Self> {
        let mut metadata = SceneFields::new();
        set(&mut metadata, "id", &id)?;
        set(&mut metadata, "created", &Timestamp::now().as_millisecond())?;
        set(&mut metadata, "mimeType", &mime)?;
        Ok(Self {
            metadata,
            prefix: Some(format!("data:{mime};base64")),
            digest: Some(digest),
        })
    }

    pub(super) fn portable(&self, assets: &CanvasAssets) -> Result<SceneFields> {
        let mut fields = self.metadata.clone();
        ensure!(
            self.prefix.is_some() == self.digest.is_some(),
            "Incomplete asset metadata"
        );
        if let (Some(prefix), Some(digest)) = (&self.prefix, &self.digest) {
            let bytes = assets.read(digest)?;
            let mut url = format!("{prefix},");
            STANDARD.encode_string(bytes, &mut url);
            set(&mut fields, "dataURL", &url)?;
        }
        Ok(fields)
    }
}
