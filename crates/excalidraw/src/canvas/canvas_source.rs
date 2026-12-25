use super::CanvasFile;
use super::CanvasFormat;
use super::CanvasScene;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::EmbeddedScene;
use super::JsonCanvas;
use super::json_canvas_companions::JsonCanvasCompanions;
use crate::excalidraw_scene_view::ExcalidrawSceneView;
use crate::interactive_scene_fields::deleted;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::fs;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use teamy_cancellation::CancellationScope;

pub(super) enum CanvasSource {
    Drawing(String),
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
        Ok(json.map(Self::Drawing))
    }

    pub(super) fn inspect(path: &Path, format: CanvasFormat) -> Result<Option<CanvasFile>> {
        let Some(source) = Self::read(path, format)? else {
            return Ok(None);
        };
        let elements = match source {
            Self::Drawing(json) => {
                if path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("json"))
                {
                    let json = json.trim_start_matches('\u{feff}').trim_start();
                    if !json.starts_with('{') {
                        return Ok(None);
                    }
                    let Some(view) = ExcalidrawSceneView::if_scene(json)? else {
                        return Ok(None);
                    };
                    view.elements
                } else {
                    ExcalidrawSceneView::read(&json)?.elements
                }
            }
            Self::JsonCanvas(scene) => scene.elements,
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
        ensure!(
            fs::metadata(path)
                .wrap_err_with(|| format!("Opening drawing {}", path.display()))?
                .is_file(),
            "Select a drawing file"
        );
        let source = CanvasSource::read(path, format)
            .wrap_err_with(|| format!("Reading {}", path.display()))?
            .ok_or_else(|| eyre!("Image does not contain an Excalidraw scene"))?;
        let scene = match source {
            CanvasSource::Drawing(json) => CanvasScene::import_excalidraw(&json, &self.assets())
                .wrap_err_with(|| format!("Importing {}", path.display()))?,
            CanvasSource::JsonCanvas(scene) => scene,
        };
        self.create_import(path, scene)
    }

    /// Explicitly restore the exact originals in an exported .canvas.assets
    /// directory. Discovery and ordinary imports never enter this path.
    pub fn import_with_assets(
        &self,
        path: &Path,
        scope: &CancellationScope,
    ) -> Result<CanvasSnapshot> {
        ensure!(
            CanvasFormat::for_path(path) == Some(CanvasFormat::JsonCanvas),
            "Companion images require a .canvas drawing"
        );
        scope.bail_if_cancelled()?;
        let json = JsonCanvasCompanions::read_drawing(path)?;
        let mut companions = JsonCanvasCompanions::open(path, self.assets(), scope)?;
        let scene = JsonCanvas::read(&json, Some(&mut companions))
            .wrap_err_with(|| format!("Restoring companion images for {}", path.display()))?;
        companions.finish()?;
        self.create_import(path, scene)
    }

    fn create_import(&self, path: &Path, scene: CanvasScene) -> Result<CanvasSnapshot> {
        let stem = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let title = stem
            .rsplit_once('.')
            .filter(|(_, suffix)| suffix.eq_ignore_ascii_case("excalidraw"))
            .map_or(stem, |(title, _)| title)
            .trim();
        self.create(
            if title.is_empty() {
                "Imported canvas"
            } else {
                title
            }
            .to_owned(),
            Some(std::path::absolute(path)?),
            scene,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_import_trims_only_one_suffix_and_supplies_a_missing_title() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let fixture = include_bytes!("../../tests/fixtures/excalidraw/smiley_embedded_v2.png");
        for (file, title) in [
            (".excalidraw.png", "Imported canvas"),
            (" .png", "Imported canvas"),
            ("plan.EXCALIDRAW.PNG", "plan"),
            ("plan.excalidraw.excalidraw.png", "plan.excalidraw"),
        ] {
            let path = dir.path().join(file);
            fs::write(&path, fixture)?;
            let imported = store.import(&path)?;
            assert_eq!(imported.summary.title, title);
            assert_eq!(imported.summary.source.as_ref(), Some(&path));
            assert_eq!(fs::read(&path)?, fixture);
        }
        Ok(())
    }
}
