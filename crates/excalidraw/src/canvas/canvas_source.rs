use super::CanvasDocument;
use super::CanvasFile;
use super::CanvasFormat;
use super::CanvasScene;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::EmbeddedScene;
use super::JsonCanvas;
use super::canvas_portable_json::CanvasPortableJson;
use super::canvas_publish::publish_when_ready;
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
    Drawing(CanvasPortableJson<'static>),
    JsonCanvas(CanvasScene),
}

impl CanvasSource {
    fn read(
        path: &Path,
        format: CanvasFormat,
        scope: Option<&CancellationScope>,
    ) -> Result<Option<Self>> {
        let json = match format {
            CanvasFormat::Png => EmbeddedScene::from_png(BufReader::new(File::open(path)?))?,
            CanvasFormat::Svg => EmbeddedScene::from_svg(&fs::read_to_string(path)?)?,
            CanvasFormat::Excalidraw => {
                return Ok(Some(Self::Drawing(CanvasPortableJson::open(path, scope)?)));
            }
            CanvasFormat::JsonCanvas => {
                return Ok(Some(Self::JsonCanvas(JsonCanvas::import(
                    &fs::read_to_string(path)?,
                )?)));
            }
        };
        Ok(json.map(|text| Self::Drawing(CanvasPortableJson::memory(text))))
    }

    pub(super) fn inspect(
        path: &Path,
        format: CanvasFormat,
        scope: &CancellationScope,
    ) -> Result<Option<CanvasFile>> {
        let Some(source) = Self::read(path, format, Some(scope))? else {
            return Ok(None);
        };
        let elements = match source {
            Self::Drawing(input) => {
                let json = input.as_str();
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
                    ExcalidrawSceneView::read(json)?.elements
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
        self.read_import(path, None)
    }

    /// Ordinary import from a tracked CLI or desktop job.
    pub fn import_scoped(&self, path: &Path, scope: &CancellationScope) -> Result<CanvasSnapshot> {
        self.read_import(path, Some(scope))
    }

    fn read_import(
        &self,
        path: &Path,
        scope: Option<&CancellationScope>,
    ) -> Result<CanvasSnapshot> {
        let format = CanvasFormat::for_path(path)
            .ok_or_else(|| eyre!("Expected .excalidraw, .json, .canvas, .png or .svg"))?;
        ensure!(
            fs::metadata(path)
                .wrap_err_with(|| format!("Opening drawing {}", path.display()))?
                .is_file(),
            "Select a drawing file"
        );
        let source = CanvasSource::read(path, format, scope)
            .wrap_err_with(|| format!("Reading {}", path.display()))?
            .ok_or_else(|| eyre!("Image does not contain an Excalidraw scene"))?;
        if let Some(scope) = scope {
            scope.bail_if_cancelled()?;
        }
        let scene = match source {
            CanvasSource::Drawing(json) => {
                CanvasScene::read_excalidraw(&json, &self.assets(), scope)
                    .wrap_err_with(|| format!("Importing {}", path.display()))?
            }
            CanvasSource::JsonCanvas(scene) => scene,
        };
        self.create_import(path, scene, scope)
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
        let json = JsonCanvasCompanions::read_drawing(path)?;
        scope.bail_if_cancelled()?;
        let mut companions = JsonCanvasCompanions::open(path, self.assets(), scope)?;
        let scene = JsonCanvas::read(&json, Some(&mut companions))
            .wrap_err_with(|| format!("Restoring companion images for {}", path.display()))?;
        companions.finish()?;
        self.create_import(path, scene, Some(scope))
    }

    fn create_import(
        &self,
        path: &Path,
        scene: CanvasScene,
        scope: Option<&CancellationScope>,
    ) -> Result<CanvasSnapshot> {
        let stem = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let title = stem
            .rsplit_once('.')
            .filter(|(_, suffix)| suffix.eq_ignore_ascii_case("excalidraw"))
            .map_or(stem, |(title, _)| title)
            .trim();
        let title = if title.is_empty() {
            "Imported canvas"
        } else {
            title
        };
        let source = std::path::absolute(path)?;
        let doc = CanvasDocument::open(scene)?;
        publish_when_ready(scope, "Publishing imported canvas", || {
            self.create_document(title.to_owned(), Some(source), doc, "Import")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_before_publication_keeps_the_library_and_drawing_unchanged() -> Result<()> {
        use teamy_cancellation::CancellationError;
        use teamy_cancellation::CancellationToken;

        let dir = tempfile::tempdir()?;
        let source = dir.path().join("source.excalidraw");
        let store = CanvasStore::new(dir.path().join("library"));
        let drawing = CanvasScene::blank()?;
        let input = drawing.excalidraw_json(&store.assets())?;
        fs::write(&source, &input)?;
        CancellationToken::new().with_scope(|scope| {
            let prepared = CanvasScene::import_excalidraw(&input, &store.assets())?;
            scope.request_cancel("Stop before admitting the document write");
            let error = store
                .create_import(&source, prepared, Some(&scope))
                .unwrap_err();
            assert!(
                error.downcast_ref::<CancellationError>().is_some(),
                "{error:#}"
            );
            eyre::Ok(())
        })?;
        assert!(!store.directory.exists());
        assert_eq!(fs::read_to_string(&source)?, input);
        let retry =
            CancellationToken::new().with_scope(|scope| store.import_scoped(&source, &scope))?;
        assert_eq!(retry.document.scene(), &drawing);
        Ok(())
    }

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
