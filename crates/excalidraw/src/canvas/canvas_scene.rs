use super::CanvasAsset;
use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasElementKind;
use super::CanvasImageMime;
use super::CanvasRect;
use super::canvas_document::new_record;
use super::canvas_portable_json::CanvasPortableJson;
use super::canvas_record::CanvasRecord;
use crate::ExcalidrawAppState;
use crate::excalidraw_scene_view::ExcalidrawSceneView;
use crate::interactive_scene_fields::SceneFieldViews;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::file_map;
use crate::interactive_scene_fields::retain_fields;
use crate::interactive_scene_fields::set;
use eyre::Context;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::io::BufWriter;
use std::io::Write;
use teamy_cancellation::CancellationScope;
use uuid::Uuid;

/// CT's revision payload. Asset bytes are never serialized into the edit log.
/// Wire fields are kept separately from the typed, render-ready projection
/// so updates touch only properties owned by the requested operation.
/// Keep the field order and Facet attributes in sync with CanvasSceneEncoding.
/// Every managed save must be byte-identical to serializing this value.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasScene {
    pub(super) header: SceneFields,
    pub(super) elements: Vec<CanvasRecord>,
    pub(super) files: BTreeMap<String, CanvasAsset>,
    pub(super) had_files: bool,
}

impl CanvasScene {
    /// Both pasted images and explicitly restored companions share one
    /// Excalidraw file entry per verified original and encoding.
    pub(super) fn image_record(
        &mut self,
        digest: CanvasAssetDigest,
        mime: CanvasImageMime,
        raster_size: Option<[u32; 2]>,
        bounds: CanvasRect,
    ) -> Result<SceneFields> {
        let file_id = self
            .files
            .iter()
            .find(|(_, f)| f.digest() == Some(&digest) && f.mime_type() == Some(mime))
            .map(|(id, _)| id.clone())
            .unwrap_or_else(|| Uuid::new_v4().simple().to_string());
        if !self.files.contains_key(&file_id) {
            let mut file = CanvasAsset::new(&file_id, digest, mime)?;
            if mime != CanvasImageMime::Svg {
                file.raster_size = raster_size;
            }
            self.files.insert(file_id.clone(), file);
        }
        let mut fields = new_record(CanvasElementKind::Image, bounds)?;
        set(&mut fields, "fileId", &file_id)?;
        set(&mut fields, "status", &"saved")?;
        set(&mut fields, "scale", &[1, 1])?;
        Ok(fields)
    }

    pub fn blank() -> Result<Self> {
        let mut header = SceneFields::new();
        set(&mut header, "type", &"excalidraw")?;
        set(
            &mut header,
            "source",
            &"https://github.com/AAFC-Cloud/Cloud-Terrastodon",
        )?;
        set(&mut header, "version", &2)?;
        set(
            &mut header,
            "appState",
            &ExcalidrawAppState {
                grid_size: None,
                view_background_color: "#ffffff".into(),
            },
        )?;
        Ok(Self {
            header,
            elements: Vec::new(),
            files: BTreeMap::new(),
            had_files: true,
        })
    }

    pub fn import_excalidraw(json: &str, assets: &CanvasAssets) -> Result<Self> {
        Self::read_excalidraw(&CanvasPortableJson::memory(json), assets, None)
    }

    pub(super) fn read_excalidraw(
        input: &CanvasPortableJson<'_>,
        assets: &CanvasAssets,
        scope: Option<&CancellationScope>,
    ) -> Result<Self> {
        let ExcalidrawSceneView {
            mut header,
            elements,
        } = ExcalidrawSceneView::read(input.as_str())?;
        let mut files = BTreeMap::new();
        // Upstream accepts a null file map as empty (data/blob.ts).
        // Keep an explicit null distinct from an absent field until an edit
        // actually attaches an image. Neither requires a revision migration.
        let mut had_files = false;
        if let Some(raw) = file_map(&header) {
            // Read both map levels together. Capturing raw file records and
            // then parsing each one again scans every image an extra time.
            let records: HashMap<String, SceneFieldViews<'_>> = facet_json::from_str_borrowed(raw)
                .wrap_err("Reading Excalidraw image map and metadata")?;
            for (id, metadata) in records {
                if let Some(scope) = scope {
                    scope.bail_if_cancelled()?;
                }
                let file = CanvasAsset::extract(metadata, input, assets, scope)
                    .wrap_err_with(|| format!("Importing image {id}"))?;
                files.insert(id, file);
            }
            header.remove("files");
            had_files = true;
        }
        Ok(Self {
            header: retain_fields(header),
            elements: elements.into_iter().map(CanvasRecord::from).collect(),
            files,
            had_files,
        })
    }

    pub fn asset(&self, id: &str) -> Option<&CanvasAsset> {
        self.files.get(id)
    }

    /// Stream the portable scene to its destination. Only one image is
    /// base64-encoded at a time, regardless of total canvas size.
    pub fn write_excalidraw(&self, writer: impl Write, assets: &CanvasAssets) -> Result<()> {
        self.write_portable(writer, assets, None)
    }

    pub(super) fn write_portable(
        &self,
        writer: impl Write,
        assets: &CanvasAssets,
        scope: Option<&CancellationScope>,
    ) -> Result<()> {
        // Facet streams object delimiters in small writes. Buffer them, and
        // let large embedded fields pass straight through to the destination.
        let mut writer = BufWriter::new(writer);
        writer.write_all(b"{\"elements\":")?;
        facet_json::to_writer_std(&mut writer, &self.elements)?;
        let write_files = self.had_files || !self.files.is_empty();
        for (key, value) in &self.header {
            if write_files && key == "files" {
                continue;
            }
            writer.write_all(b",")?;
            facet_json::to_writer_std(&mut writer, key)?;
            writer.write_all(b":")?;
            writer.write_all(value.as_str().as_bytes())?;
        }
        if write_files {
            writer.write_all(b",\"files\":{")?;
            for (i, (id, file)) in self.files.iter().enumerate() {
                if let Some(scope) = scope {
                    scope.bail_if_cancelled()?;
                }
                if i > 0 {
                    writer.write_all(b",")?;
                }
                let metadata = file.portable(assets)?;
                facet_json::to_writer_std(&mut writer, id)?;
                writer.write_all(b":")?;
                facet_json::to_writer_std(&mut writer, &metadata)?;
            }
            writer.write_all(b"}")?;
        }
        writer.write_all(b"}")?;
        writer.flush()?;
        Ok(())
    }

    pub fn excalidraw_json(&self, assets: &CanvasAssets) -> Result<String> {
        self.portable_json(assets, None)
    }

    pub(super) fn portable_json(
        &self,
        assets: &CanvasAssets,
        scope: Option<&CancellationScope>,
    ) -> Result<String> {
        let mut data = Vec::new();
        self.write_portable(&mut data, assets, scope)?;
        Ok(String::from_utf8(data)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    #[test]
    fn absent_null_and_empty_files_survive_until_the_first_image_is_attached() -> Result<()> {
        use crate::CanvasAction;
        use crate::CanvasClipboard;
        use crate::CanvasDocument;
        use crate::CanvasStore;

        let dir = tempfile::tempdir()?;
        let assets = CanvasStore::new(dir.path().to_owned()).assets();
        let drawing =
            CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Text {
                at: [0., 0.],
                text: "Portable".into(),
            }])?;
        let png = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let bounds = CanvasRect::between([8., 8.], [108., 108.]);
        for state in [None, Some(None), Some(Some(SceneFields::new()))] {
            let mut scene = drawing.scene().clone();
            scene.had_files = false;
            if let Some(files) = state {
                set(&mut scene.header, "files", &files)?;
            }
            let initial = scene.excalidraw_json(&assets)?;
            let loaded = CanvasScene::import_excalidraw(&initial, &assets)?;
            assert!(loaded.files.is_empty());
            let stored = facet_json::to_string(&loaded)?;
            let reopened: CanvasScene = facet_json::from_str(&stored)?;
            let untouched = reopened.excalidraw_json(&assets)?;
            assert_eq!(
                facet_json::from_str::<SceneFields>(&untouched)?,
                facet_json::from_str::<SceneFields>(&initial)?
            );
            let doc = CanvasDocument::open(reopened)?;
            let clip = CanvasClipboard::read(&initial, &assets)?.unwrap();
            assert_eq!(clip.paste(&doc, [200., 200.])?.drawing().elements.len(), 2);
            let edited = doc.insert_image(&assets, png, CanvasImageMime::Png, bounds)?;
            let wire = edited.scene().excalidraw_json(&assets)?;
            assert_eq!(wire.matches("\"files\":").count(), 1);
            let exported = CanvasScene::import_excalidraw(&wire, &assets)?;
            assert_eq!(exported.files.len(), 1);
            assert_eq!(exported.elements.len(), 2);
            let digest = exported.files.values().next().unwrap().digest().unwrap();
            assert_eq!(assets.read(digest)?, png);
        }
        Ok(())
    }

    #[test]
    fn revisions_externalize_originals_without_losing_unknown_data() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let assets = CanvasAssets {
            directory: dir.path().join("assets"),
        };
        let png = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
        let mut scene = CanvasScene::blank()?;
        set(&mut scene.header, "extension", &u64::MAX)?;
        let mut file = SceneFields::new();
        set(
            &mut file,
            "dataURL",
            &format!("data:image/png;base64,{}", STANDARD.encode(png)),
        )?;
        set(&mut file, "vendor", &"unknown")?;
        let mut files = BTreeMap::new();
        files.insert("../opaque", file);
        set(&mut scene.header, "files", &files)?;
        scene.had_files = false;
        let source = scene.excalidraw_json(&assets)?;
        // Discovery, the file index and the selected record must all point
        // into the same input. A second copy of files can dwarf the drawing.
        let view = ExcalidrawSceneView::read(&source)?;
        let record = view.header["files"].as_str();
        let map: HashMap<String, SceneFieldViews<'_>> = facet_json::from_str_borrowed(record)?;
        let raw = map["../opaque"]["dataURL"].as_str();
        let payload: std::borrow::Cow<'_, str> = facet_json::from_str_borrowed(raw)?;
        let input = source.as_bytes().as_ptr_range();
        for slice in [record, raw, payload.as_ref()] {
            assert!(
                input.contains(&slice.as_ptr()),
                "Made a {}-byte copy",
                slice.len()
            );
        }
        let imported = CanvasScene::import_excalidraw(&source, &assets)?;
        let serialized = facet_json::to_string(&imported)?;
        assert!(!serialized.contains("iVBOR"));
        let restored: CanvasScene = facet_json::from_str(&serialized)?;
        let portable = restored.excalidraw_json(&assets)?;
        // A short destination can fail on the final buffered write.
        // Never publish a truncated document as a successful export.
        let mut short = vec![0_u8; portable.len() - 1];
        assert!(restored.write_excalidraw(&mut short[..], &assets).is_err());
        assert_eq!(
            facet_json::from_str::<SceneFields>(&portable)?,
            facet_json::from_str::<SceneFields>(&source)?
        );
        assert!(portable.contains(&STANDARD.encode(png)));
        assert!(portable.contains(&u64::MAX.to_string()));
        assert!(portable.contains("unknown"));
        assert_eq!(
            restored,
            CanvasScene::import_excalidraw(&portable, &assets)?
        );
        assert_eq!(std::fs::read_dir(&assets.directory)?.count(), 1);
        let digest = restored.asset("../opaque").unwrap().digest().unwrap();
        std::fs::write(assets.path(digest), b"changed")?;
        assert!(restored.excalidraw_json(&assets).is_err());
        assert!("../../opaque".parse::<crate::CanvasAssetDigest>().is_err());
        Ok(())
    }
}
