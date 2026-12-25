use super::CanvasFile;
use super::CanvasFormat;
use super::CanvasScene;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::EmbeddedScene;
use super::JsonCanvas;
use crate::ExcalidrawInteractiveDocument;
use crate::interactive_scene_fields::deleted;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::fs;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub(super) enum CanvasSource {
    Drawing(ExcalidrawInteractiveDocument),
    JsonCanvas(CanvasScene),
}

impl CanvasSource {
    fn read(path: &Path, format: CanvasFormat) -> Result<Option<Self>> {
        let json = match format {
            CanvasFormat::Png => EmbeddedScene::from_png(BufReader::new(File::open(path)?))?,
            CanvasFormat::Svg => EmbeddedScene::from_svg(&fs::read_to_string(path)?)?,
            CanvasFormat::Excalidraw => Some(fs::read_to_string(path)?),
            CanvasFormat::JsonCanvas => {
                return Ok(Some(Self::JsonCanvas(JsonCanvas::import(
                    &fs::read_to_string(path)?,
                )?)));
            }
        };
        let Some(json) = json else {
            return Ok(None);
        };
        let document = ExcalidrawInteractiveDocument::from_json(&json)?;
        Ok(Some(Self::Drawing(document)))
    }

    pub(super) fn inspect(path: &Path, format: CanvasFormat) -> Result<Option<CanvasFile>> {
        let Some(source) = Self::read(path, format)? else {
            return Ok(None);
        };
        let elements = match &source {
            Self::Drawing(d) => d.elements(),
            Self::JsonCanvas(scene) => &scene.elements,
        };
        Ok(Some(CanvasFile {
            path: path.to_owned(),
            format,
            elements: elements.iter().filter(|e| !deleted(e)).count(),
        }))
    }
}

impl CanvasStore {
    /// Import into a fresh managed document. No writes are made beside the
    /// source. File, URL and tab references remain inert.
    pub fn import(&self, path: &Path) -> Result<CanvasSnapshot> {
        let format = CanvasFormat::for_path(path)
            .ok_or_else(|| eyre!("Expected .excalidraw, .json, .canvas, .png or .svg"))?;
        ensure!(path.is_file(), "Select a drawing file");
        let source = CanvasSource::read(path, format)
            .wrap_err_with(|| format!("Reading {}", path.display()))?
            .ok_or_else(|| eyre!("Image does not contain an Excalidraw scene"))?;
        let scene = match source {
            CanvasSource::Drawing(document) => {
                CanvasScene::from_document(document, &self.assets())?
            }
            CanvasSource::JsonCanvas(scene) => scene,
        };
        let title = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("Imported canvas");
        self.create(
            title.trim_end_matches(".excalidraw").to_owned(),
            Some(std::path::absolute(path)?),
            scene,
        )
    }
}
