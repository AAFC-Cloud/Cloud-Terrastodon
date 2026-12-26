use super::CanvasExportOptions;
use super::CanvasExportRegion;
use super::CanvasFormat;
use super::CanvasId;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::JsonCanvas;
use super::canvas_publish::publish_output;
use super::canvas_publish::stage_output;
use super::canvas_render::CanvasRender;
use crate::interactive_scene_fields::non_null;
use eyre::Context;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

/// Receipt for an explicit create-only export. Keep any reported assets
/// directory beside the JSON Canvas file when moving it to another machine.
#[derive(Debug, Clone, Facet)]
pub struct CanvasExport {
    pub id: CanvasId,
    pub revision: u64,
    pub format: CanvasFormat,
    pub path: PathBuf,
    pub assets: Option<PathBuf>,
    pub warnings: Vec<String>,
}

impl CanvasStore {
    /// Prepare outside the protected write, then publish only complete files.
    pub fn export(
        &self,
        snapshot: &CanvasSnapshot,
        path: &Path,
        options: CanvasExportOptions,
        scope: &CancellationScope,
    ) -> Result<CanvasExport> {
        let allow_lossy = options.allow_lossy;
        let format = CanvasFormat::for_path(path).ok_or_else(|| {
            eyre!("Choose an export filename ending in .excalidraw, .json, .canvas, .png or .svg")
        })?;
        ensure!(
            matches!(format, CanvasFormat::Png | CanvasFormat::Svg)
                || (!options.embed_scene
                    && options.region == CanvasExportRegion::All
                    && options.scale.is_none()),
            "Scale, current view, selection and embedded scenes apply only to PNG or SVG"
        );
        ensure!(
            format == CanvasFormat::JsonCanvas || !allow_lossy,
            "Lossy conversion applies only to JSON Canvas"
        );
        ensure!(
            !path.try_exists()?,
            "Destination already exists. Choose a new file."
        );
        let mut receipt = CanvasExport {
            id: snapshot.summary.id,
            revision: snapshot.summary.revision.number,
            format,
            path: path.to_owned(),
            assets: None,
            warnings: snapshot.summary.warnings.clone(),
        };
        match format {
            CanvasFormat::Excalidraw => {
                let output = stage_output(path, |file| {
                    snapshot
                        .document
                        .scene()
                        .write_portable(file, &self.assets(), Some(scope))
                })?;
                scope.with_deferral("Publishing Excalidraw file", |_| {
                    publish_output(output, path)
                })?;
                if non_null(&snapshot.document.scene().header, "ctJsonCanvas").is_some()
                    || snapshot
                        .document
                        .drawing()
                        .elements
                        .iter()
                        .any(|item| item.json_edge || item.json_node.is_some())
                {
                    receipt.warnings.push("JSON Canvas references remain inert unless imported as images. External editors may drop CT extension data.".into());
                }
            }
            CanvasFormat::JsonCanvas => {
                receipt.assets = self.export_json_canvas(snapshot, path, allow_lossy, scope)?;
                if receipt.assets.is_some() {
                    receipt.warnings.push("Keep the drawing and its matching .assets folder together. Use Import with images or import --with-assets to restore these originals in CT.".into());
                }
                if allow_lossy {
                    receipt.warnings.push("JSON Canvas uses integer boxes and routed edges. Drawing styles, curve points, rotation and unsupported elements can be approximated. The original revision is unchanged.".into());
                }
                receipt.warnings.push("Existing external references are preserved as paths without reading or copying the referenced files.".into());
            }
            CanvasFormat::Png | CanvasFormat::Svg => {
                let assets = self.assets();
                let render = CanvasRender::new(&snapshot.document, &assets, options)?;
                let output = stage_output(path, |file| {
                    if format == CanvasFormat::Png {
                        render.png(file, scope)
                    } else {
                        render.svg(file, scope)
                    }
                })?;
                scope.with_deferral("Publishing a canvas image", |_| {
                    publish_output(output, path)
                })?;
                if let Some(ch) = render.missing_glyph.get() {
                    receipt.warnings.push(format!(
                        "PNG uses ? for unavailable characters, starting with U+{:04X}. SVG and editable exports retain the text.",
                        *ch as u32
                    ));
                }
                receipt.warnings.push("Static rendering approximates hand-drawn strokes, complex SVGs, fonts and bindings. Unsupported elements appear as outlines.".into());
                receipt.warnings.push(if options.embed_scene {
                    "This image includes the full editable drawing, original assets, deleted records and offscreen elements. Review before sharing."
                } else if format == CanvasFormat::Svg {
                    "No editable scene. SVG clipping and cropping can leave the whole underlying image in the output. Use a flat PNG to share visible pixels only."
                } else {
                    "Flattened PNG contains visible pixels only. Keep the source drawing to edit it later."
                }.into());
            }
        }
        Ok(receipt)
    }

    fn export_json_canvas(
        &self,
        snapshot: &CanvasSnapshot,
        path: &Path,
        allow_lossy: bool,
        scope: &CancellationScope,
    ) -> Result<Option<PathBuf>> {
        let asset_dir = super::json_canvas_companions::directory_name(path)?;
        let directory = path.with_file_name(&asset_dir);
        let mut images = HashMap::new();
        let mut copies = BTreeMap::new();
        for item in &snapshot.document.drawing().elements {
            scope.bail_if_cancelled()?;
            let Some(id) = &item.file_id else {
                continue;
            };
            let file = snapshot
                .document
                .scene()
                .asset(id)
                .ok_or_else(|| eyre!("Missing image {id}"))?;
            let digest = file
                .digest()
                .ok_or_else(|| eyre!("Cannot export unsupported local image {id}"))?;
            let Some(mime) = file.mime_type() else {
                bail!("Unsupported JSON Canvas image format for {id}");
            };
            let filename = format!("{digest}.{}", mime.extension());
            images.insert(id.clone(), format!("{asset_dir}/{filename}"));
            copies.insert(filename, digest);
        }
        let json = JsonCanvas::export(&snapshot.document, &images, allow_lossy)?;
        ensure!(
            copies.is_empty() || !directory.try_exists()?,
            "The companion folder already exists. Choose a new drawing name."
        );
        // Verify and stage every original before publishing any file. A
        // missing source must not strand a partial folder or block a retry.
        let manifest = stage_output(path, |file| {
            file.write_all(json.as_bytes())?;
            Ok(())
        })?;
        drop(json);
        let mut pending = Vec::with_capacity(copies.len());
        let assets = self.assets();
        for (name, digest) in copies {
            scope.bail_if_cancelled()?;
            let bytes = assets.read(digest)?;
            let file = stage_output(path, |file| {
                file.write_all(&bytes)?;
                Ok(())
            })?;
            pending.push((directory.join(name), file));
        }
        scope.with_deferral("Publishing JSON Canvas and its originals", |_| {
            if pending.is_empty() {
                publish_output(manifest, path)?;
                return Ok(None);
            }
            fs::create_dir(&directory).wrap_err_with(|| {
                format!("Creating fresh image directory {}", directory.display())
            })?;
            // All remaining operations are create-only renames on the
            // destination volume. Keep the manifest last. A concurrent
            // writer or I/O failure must never cause us to erase originals.
            let partial = || {
                format!(
                    "Partial export. Originals already published to {} were retained.",
                    directory.display()
                )
            };
            for (path, file) in pending {
                publish_output(file, &path).wrap_err_with(partial)?;
            }
            publish_output(manifest, path).wrap_err_with(partial)?;
            Ok(Some(directory))
        })
    }
}

cloud_terrastodon_registry::register_thing!(CanvasExport);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasImageMime;
    use crate::CanvasRect;
    use crate::CanvasScene;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn selection_exports_never_fall_back_to_sharing_an_entire_document() -> Result<()> {
        use crate::CanvasAction;

        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let blank = store.create("Release".parse()?, None, CanvasScene::blank()?)?;
        let first = store.apply(
            &blank,
            &[CanvasAction::Text {
                at: [0., 0.],
                text: "Private draft".into(),
            }],
        )?;
        let head = store.apply(
            &first,
            &[CanvasAction::Text {
                at: [20., 20.],
                text: "Public".into(),
            }],
        )?;
        let old = store.open_at(head.summary.id, Some(first.summary.revision.number))?;
        let deselected = store.apply(&head, &[CanvasAction::Select { ids: Vec::new() }])?;
        let selected = CanvasExportOptions {
            region: CanvasExportRegion::Selection,
            ..Default::default()
        };
        let out = dir.path().join("out");
        fs::create_dir(&out)?;
        CancellationToken::new().with_scope(|scope| {
            for (snapshot, extension, options) in [
                (&old, "png", selected),
                (&deselected, "svg", selected),
                (&head, "excalidraw", selected),
                (&head, "canvas", selected),
                (
                    &head,
                    "canvas",
                    CanvasExportOptions {
                        region: CanvasExportRegion::View,
                        ..selected
                    },
                ),
                (
                    &head,
                    "svg",
                    CanvasExportOptions {
                        embed_scene: true,
                        ..selected
                    },
                ),
            ] {
                let path = out.join(format!("release.{extension}"));
                assert!(store.export(snapshot, &path, options, &scope).is_err());
                assert_eq!(fs::read_dir(&out)?.count(), 0);
            }
            store.export(&head, &out.join("release.png"), selected, &scope)?;
            Ok(())
        })
    }

    #[test]
    fn broken_second_original_leaves_no_partial_folder_and_the_same_name_can_be_retried()
    -> Result<()> {
        use crate::CanvasRaster;

        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let assets = store.assets();
        let base = store.create("Two originals".parse()?, None, CanvasScene::blank()?)?;
        let mut doc = base.document.clone();
        for (x, value) in [(0., 64), (100., 192)] {
            let png = CanvasRaster::from_rgba(4, 4, [value, 32, 120, 255].repeat(16))?.png()?;
            doc = doc.insert_image(
                &assets,
                &png,
                CanvasImageMime::Png,
                CanvasRect::between([x, 0.], [x + 64., 64.]),
            )?;
        }
        let saved = store.commit(&base, doc, "Two images")?;
        let files = &saved.document.scene().files;
        assert_eq!(files.len(), 2);
        let second = files.values().filter_map(|f| f.digest()).max().unwrap();
        let bytes = assets.read(second)?;
        fs::write(assets.path(second), b"damaged")?;
        let output = dir.path().join("delivery");
        fs::create_dir(&output)?;
        let path = output.join("pair.canvas");
        let attempt = || {
            let options = CanvasExportOptions {
                allow_lossy: true,
                ..Default::default()
            };
            CancellationToken::new()
                .with_scope(|scope| store.export(&saved, &path, options, &scope))
        };
        let error = attempt().unwrap_err();
        assert!(format!("{error:#}").contains("integrity"));
        assert_eq!(fs::read_dir(&output)?.count(), 0);

        fs::write(assets.path(second), &bytes)?;
        let receipt = attempt()?;
        let folder = receipt.assets.unwrap();
        assert_eq!(fs::read_dir(&folder)?.count(), 2);
        let copy = folder.join(format!("{second}.png"));
        assert_eq!(fs::read(&copy)?, bytes);
        let original = fs::read(&path)?;
        assert!(attempt().is_err());
        assert_eq!(fs::read(&copy)?, bytes);
        assert_eq!(fs::read(&path)?, original);
        Ok(())
    }

    #[test]
    fn cancelling_each_export_keeps_the_requested_file_available_for_retry() -> Result<()> {
        use teamy_cancellation::CancellationError;

        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let drawing = store.create("Blank".parse()?, None, CanvasScene::blank()?)?;
        for ext in ["excalidraw", "canvas", "png", "svg"] {
            let path = dir.path().join(format!("drawing.{ext}"));
            let options = CanvasExportOptions::default();
            let result = CancellationToken::new().with_scope(|scope| {
                scope.request_cancel("Cancel before publication");
                store.export(&drawing, &path, options, &scope)
            });
            let error = result.unwrap_err();
            assert!(
                error.downcast_ref::<CancellationError>().is_some(),
                "{error:#}"
            );
            assert!(!path.exists());
            CancellationToken::new()
                .with_scope(|scope| store.export(&drawing, &path, options, &scope))?;
            assert!(path.metadata()?.len() > 0);
        }
        Ok(())
    }

    #[test]
    fn export_is_create_only_and_publishes_original_assets() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("store"));
        let base = store.create("Example".parse()?, None, CanvasScene::blank()?)?;
        let bytes = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let document = base.document.insert_image(
            &store.assets(),
            bytes,
            CanvasImageMime::Png,
            CanvasRect::between([0., 0.], [64., 64.]),
        )?;
        let snapshot = store.commit(&base, document, "Image")?;
        let path = dir.path().join("example.excalidraw");
        let export = |snapshot: &CanvasSnapshot, path: &Path, allow_lossy| {
            let options = CanvasExportOptions {
                allow_lossy,
                ..Default::default()
            };
            CancellationToken::new()
                .with_scope(|scope| store.export(snapshot, path, options, &scope))
        };
        export(&snapshot, &path, false)?;
        let first = fs::read(&path)?;
        assert!(export(&base, &path, false).is_err());
        assert_eq!(fs::read(&path)?, first);
        assert!(
            store
                .import(&path)?
                .document
                .same_content(&snapshot.document)
        );
        let path = path.with_extension("canvas");
        assert!(export(&snapshot, &path, false).is_err());
        assert!(!path.exists());
        let receipt = export(&snapshot, &path, true)?;
        assert!(receipt.assets.unwrap().is_dir());
        let model: JsonCanvas = facet_json::from_str(&fs::read_to_string(&path)?)?;
        let image = model.nodes[0].file.as_ref().unwrap();
        assert_eq!(fs::read(dir.path().join(image))?, bytes);
        Ok(())
    }
}
