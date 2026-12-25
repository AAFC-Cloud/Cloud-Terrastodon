use super::CanvasExportOptions;
use super::CanvasFormat;
use super::CanvasId;
use super::CanvasSnapshot;
use super::CanvasStore;
use super::JsonCanvas;
use super::canvas_assets::publish;
use super::canvas_render::CanvasRender;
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
    pub fn export(
        &self,
        snapshot: &CanvasSnapshot,
        path: &Path,
        allow_lossy: bool,
    ) -> Result<CanvasExport> {
        self.export_with(
            snapshot,
            path,
            CanvasExportOptions {
                allow_lossy,
                ..Default::default()
            },
        )
    }

    pub fn export_with(
        &self,
        snapshot: &CanvasSnapshot,
        path: &Path,
        options: CanvasExportOptions,
    ) -> Result<CanvasExport> {
        let allow_lossy = options.allow_lossy;
        let format = CanvasFormat::for_path(path).ok_or_else(|| {
            eyre!("Choose an export filename ending in .excalidraw, .json, .canvas, .png or .svg")
        })?;
        ensure!(
            matches!(format, CanvasFormat::Png | CanvasFormat::Svg)
                || (!options.embed_scene && !options.current_view && options.scale.is_none()),
            "Scale, current view and embedded scenes apply only to PNG or SVG"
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
                publish(path, false, |file| {
                    snapshot
                        .document
                        .scene()
                        .write_excalidraw(file, &self.assets())
                })?;
                if snapshot
                    .document
                    .scene()
                    .header
                    .contains_key("ctJsonCanvas")
                {
                    receipt.warnings.push("JSON Canvas links and files are represented as inert labels. External editors may drop CT extension data.".into());
                }
            }
            CanvasFormat::JsonCanvas => {
                receipt.assets = self.export_json_canvas(snapshot, path, allow_lossy)?;
                if allow_lossy {
                    receipt.warnings.push("JSON Canvas uses integer boxes and routed edges. Drawing styles, curve points, rotation and unsupported elements can be approximated. The original revision is unchanged.".into());
                }
                receipt.warnings.push("Existing external references are preserved as paths without reading or copying the referenced files.".into());
            }
            CanvasFormat::Png | CanvasFormat::Svg => {
                let assets = self.assets();
                let render = CanvasRender::new(&snapshot.document, &assets, options)?;
                publish(path, false, |file| {
                    if format == CanvasFormat::Png {
                        render.png(file)
                    } else {
                        render.svg(file)
                    }
                })?;
                receipt.warnings.push("Static rendering approximates hand-drawn strokes, complex SVGs, fonts and bindings. Unsupported elements appear as outlines.".into());
                receipt.warnings.push(if options.embed_scene {
                    "This image includes the full editable drawing, original assets, deleted records and offscreen elements. Review before sharing."
                } else if format==CanvasFormat::Svg {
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
    ) -> Result<Option<PathBuf>> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| eyre!("Expected a UTF-8 output filename"))?;
        let asset_dir = format!("{name}.assets");
        let directory = path.with_file_name(&asset_dir);
        let mut images = HashMap::new();
        let mut copies = BTreeMap::new();
        for item in &snapshot.document.drawing().elements {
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
            let ext = match file.mime_type().as_deref() {
                Some("image/png") => "png",
                Some("image/jpeg") => "jpg",
                Some("image/svg+xml") => "svg",
                _ => {
                    bail!("Unsupported JSON Canvas image format for {id}");
                }
            };
            let filename = format!("{}.{ext}", blake3::Hash::from_hex(digest)?.to_hex());
            images.insert(id.clone(), format!("{asset_dir}/{filename}"));
            copies.insert(filename, digest);
        }
        let json = JsonCanvas::export(&snapshot.document, &images, allow_lossy)?;
        let assets_dir = if copies.is_empty() {
            None
        } else {
            fs::create_dir(&directory).wrap_err_with(|| {
                format!("Creating fresh image directory {}", directory.display())
            })?;
            for (name, digest) in copies {
                let bytes = self.assets().read(digest)?;
                publish(&directory.join(name), false, |file| {
                    file.write_all(&bytes)?;
                    Ok(())
                })
                .wrap_err_with(|| {
                    format!(
                        "Partial export. Original images already copied to {} were retained.",
                        directory.display()
                    )
                })?;
            }
            Some(directory)
        };
        publish(path, false, |file| {
            file.write_all(json.as_bytes())?;
            Ok(())
        })?;
        Ok(assets_dir)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasExport);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasRect;
    use crate::CanvasScene;

    #[test]
    fn export_is_create_only_and_publishes_original_assets() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("store"));
        let base = store.create("Example".into(), None, CanvasScene::blank()?)?;
        let bytes = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let document = base.document.insert_image(
            &store.assets(),
            bytes,
            "image/png",
            CanvasRect::between([0., 0.], [64., 64.]),
        )?;
        let snapshot = store.commit(&base, document, "Image")?;
        let path = dir.path().join("example.excalidraw");
        store.export(&snapshot, &path, false)?;
        let first = fs::read(&path)?;
        assert!(store.export(&base, &path, false).is_err());
        assert_eq!(fs::read(&path)?, first);
        assert!(
            store
                .import(&path)?
                .document
                .same_content(&snapshot.document)
        );
        let path = path.with_extension("canvas");
        assert!(store.export(&snapshot, &path, false).is_err());
        assert!(!path.exists());
        let receipt = store.export(&snapshot, &path, true)?;
        assert!(receipt.assets.unwrap().is_dir());
        let model: JsonCanvas = facet_json::from_str(&fs::read_to_string(&path)?)?;
        let image = model.nodes[0].file.as_ref().unwrap();
        assert_eq!(fs::read(dir.path().join(image))?, bytes);
        Ok(())
    }
}
