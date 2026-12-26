use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::CanvasScene;
use super::JsonCanvasNode;
use super::JsonCanvasNodeKind;
use super::json_canvas_location::JsonCanvasLocation;
use crate::interactive_scene_fields::SceneFields;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use same_file::Handle;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

/// Authority for one explicit JSON Canvas companion import. Derive the
/// folder from the selected drawing and the leaf from a typed digest.
/// No user-supplied file or URL field ever becomes a path component.
pub(super) struct JsonCanvasCompanions<'a> {
    directory: PathBuf,
    prefix: String,
    folder: Handle,
    assets: CanvasAssets,
    loaded: HashMap<CanvasAssetDigest, CanvasImage>,
    scope: &'a CancellationScope,
}

pub(super) fn directory_name(path: &Path) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| eyre!("Expected a UTF-8 JSON Canvas filename"))?;
    Ok(format!("{name}.assets"))
}

impl<'a> JsonCanvasCompanions<'a> {
    pub fn read_drawing(path: &Path) -> Result<String> {
        let mut json = String::new();
        JsonCanvasLocation::Drawing
            .open(path)?
            .read_to_string(&mut json)
            .wrap_err_with(|| format!("Reading {}", path.display()))?;
        Ok(json)
    }

    pub fn open(path: &Path, assets: CanvasAssets, scope: &'a CancellationScope) -> Result<Self> {
        let name = directory_name(path)?;
        let directory = path.with_file_name(&name);
        let folder = JsonCanvasLocation::Directory.open(&directory).wrap_err_with(|| format!(
            "Expected a local companion folder at {}. Use ordinary import to keep references instead", directory.display()
        ))?;
        let folder = Handle::from_file(folder)?;
        Ok(Self {
            prefix: format!("{name}/"),
            directory,
            folder,
            assets,
            loaded: HashMap::new(),
            scope,
        })
    }

    pub fn image(
        &mut self,
        node: &JsonCanvasNode,
        scene: &mut CanvasScene,
    ) -> Result<Option<SceneFields>> {
        self.scope.bail_if_cancelled()?;
        if node.kind != JsonCanvasNodeKind::File || node.subpath.is_some() {
            return Ok(None);
        }
        let Some(name) = node
            .file
            .as_deref()
            .and_then(|path| path.strip_prefix(&self.prefix))
        else {
            return Ok(None);
        };
        let Some((stem, ext)) = name.split_once('.') else {
            return Ok(None);
        };
        let Ok(digest) = stem.parse::<CanvasAssetDigest>() else {
            return Ok(None);
        };
        let Some(mime) = companion_type(ext) else {
            return Ok(None);
        };
        let leaf = format!("{digest}.{}", mime.extension());
        if leaf != name {
            return Ok(None);
        }

        let size = if let Some(previous) = self.loaded.get(&digest) {
            ensure!(
                previous.mime() == mime,
                "Conflicting image types for companion {digest}"
            );
            previous.size()
        } else {
            let candidate = self.directory.join(leaf);
            let image = self
                .restore(&candidate, digest, mime)
                .wrap_err_with(|| format!("Restoring companion {}", candidate.display()))?;
            let size = image.size();
            self.loaded.insert(digest, image);
            size
        };
        scene
            .image_record(digest, mime, Some(size), node.bounds())
            .map(Some)
    }

    fn restore(
        &self,
        path: &Path,
        digest: CanvasAssetDigest,
        mime: CanvasImageMime,
    ) -> Result<CanvasImage> {
        let mut file = JsonCanvasLocation::Companion(&self.folder).open(path)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        ensure!(
            CanvasAssetDigest::of(&bytes) == digest,
            "The companion contents do not match the exported filename"
        );
        self.scope.bail_if_cancelled()?;
        if mime == CanvasImageMime::Svg {
            // The canvas SVG reader disables both local and data URL resolution.
            let svg = std::str::from_utf8(&bytes)?;
            self.scope.with_deferral("Saving a canvas vector", |_| {
                CanvasImage::vector(&self.assets, svg)
            })
        } else {
            let (raster, decoded) = CanvasRaster::decode(&bytes)?;
            ensure!(
                decoded == mime,
                "The companion does not match its image type"
            );
            self.scope.with_deferral("Saving a canvas image", |_| {
                CanvasImage::save(&self.assets, &raster, &bytes, mime)
            })
        }
    }

    pub fn finish(self) -> Result<()> {
        self.scope.bail_if_cancelled()?;
        ensure!(
            !self.loaded.is_empty(),
            "No CT-exported companion images matched this drawing. Use ordinary import to keep references."
        );
        Ok(())
    }
}

fn companion_type(extension: &str) -> Option<CanvasImageMime> {
    if extension == "svg" {
        Some(CanvasImageMime::Svg)
    } else {
        image::ImageFormat::from_extension(extension).and_then(CanvasImageMime::raster)
    }
}
