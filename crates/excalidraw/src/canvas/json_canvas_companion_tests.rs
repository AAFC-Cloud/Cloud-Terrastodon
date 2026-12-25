use super::CanvasAction;
use super::CanvasAssetDigest;
use super::CanvasElementKind;
use super::CanvasIcon;
use super::CanvasImage;
use super::CanvasRaster;
use super::CanvasStore;
use super::JsonCanvas;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use eyre::Result;
use std::fs;
use std::path::Path;
use teamy_cancellation::CancellationToken;

const SAMPLE: &str = include_str!("../../tests/fixtures/jsoncanvas/sample.canvas");

#[test]
fn verified_companions_restore_shared_images_and_move_with_the_next_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = CanvasStore::new(dir.path().join("source"));
    let sample =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/jsoncanvas/sample.canvas");
    let base = source.import(&sample)?;
    let raster = CanvasRaster::from_rgba(16, 8, [8, 100, 140, 95].repeat(128))?;
    let photo = CanvasImage::paste(&source.assets(), &raster)?;
    let key = &CanvasIcon::search("strg acct")?[0].key;
    let icon = CanvasIcon::prepare(&source.assets(), key)?;
    let doc = photo.place(&base.document, [360., 175.], Some(160.))?;
    let doc = photo.place(&doc, [560., 175.], Some(160.))?;
    let doc = icon.place(&doc, [760., 175.], Some(80.))?;
    let drawing = source.commit(&base, doc, "Images")?;
    let path = dir.path().join("Σ map.canvas");
    let receipt = source.export(&drawing, &path, true)?;
    let folder = receipt.assets.unwrap();
    assert_eq!(fs::read_dir(&folder)?.count(), 2);
    let original = fs::read_to_string(&path)?;
    let mut exported: JsonCanvas = facet_json::from_str(&original)?;
    let target = CanvasStore::new(dir.path().join("destination"));
    let plain = target.import(&path)?;
    assert!(plain.document.scene().files.is_empty());
    let id = exported.nodes[5].id.clone();
    assert_eq!(
        plain.document.drawing().element(&id).unwrap().reference,
        exported.nodes[5].file
    );
    CancellationToken::new().with_scope(|scope| {
        let restored = target.import_with_assets(&path, &scope)?;
        assert_eq!(fs::read_to_string(&path)?, original);
        let scene = restored.document.scene();
        assert_eq!(scene.files.len(), 2);
        let view = restored.document.drawing();
        for node in &exported.nodes[5..] {
            let element = view.element(&node.id).unwrap();
            assert_eq!(element.kind, CanvasElementKind::Image);
            assert_eq!(element.bounds, node.bounds());
            assert!(element.reference.is_none());
        }
        let left = view.element(&id).unwrap();
        let right = view.element(&exported.nodes[6].id).unwrap();
        assert_eq!(left.file_id, right.file_id);
        let original_photo = scene.asset(left.file_id.as_ref().unwrap()).unwrap();
        assert_eq!(
            target.assets().read(original_photo.digest().unwrap())?,
            raster.png()?
        );
        assert_eq!(
            target.assets().read(icon.digest())?,
            CanvasIcon::svg(key)?.as_bytes()
        );
        // These ordinary relative paths are still cards, even in this mode.
        assert_eq!(
            view.element(&exported.nodes[2].id).unwrap().reference,
            exported.nodes[2].file
        );
        let portable = dir.path().join("transfer.excalidraw");
        target.export(&restored, &portable, false)?;
        let transported = target.import(&portable)?;
        let out = dir.path().join("renamed.canvas");
        let saved = target.export(&transported, &out, false)?;
        let assets = saved.assets.unwrap();
        assert_eq!(fs::read_dir(assets)?.count(), 2);
        for node in &mut exported.nodes[5..] {
            let file = node.file.as_mut().unwrap();
            *file = file.replace("Σ map.canvas.assets/", "renamed.canvas.assets/");
        }
        let revised: JsonCanvas = facet_json::from_str(&fs::read_to_string(&out)?)?;
        assert_eq!(revised, exported);
        let reopened = target.import_with_assets(&out, &scope)?;
        let duplicate = target.apply(
            &reopened,
            &[
                CanvasAction::Select {
                    ids: vec![revised.nodes[5].id.clone()],
                },
                CanvasAction::Duplicate { delta: [10., 10.] },
            ],
        )?;
        assert_eq!(duplicate.document.scene().files.len(), 2);
        assert_eq!(
            duplicate.document.selected().unwrap().kind,
            CanvasElementKind::Image
        );
        Ok(())
    })
}

#[test]
fn companion_import_limits_paths_and_checks_content_before_publishing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().join("destination"));
    let path = dir.path().join("sample.canvas");
    let folder = dir.path().join("sample.canvas.assets");
    fs::create_dir(&folder)?;
    let image = CanvasRaster::from_rgba(2, 2, [250, 40, 120, 255].repeat(4))?.png()?;
    let digest = CanvasAssetDigest::of(&image);
    let leaf = format!("{digest}.png");
    let mut input: JsonCanvas = facet_json::from_str(SAMPLE)?;
    let save = |input: &JsonCanvas| -> Result<()> {
        fs::write(&path, facet_json::to_string(input)?)?;
        Ok(())
    };
    CancellationToken::new().with_scope(|scope| {
        fs::write(dir.path().join(&leaf), &image)?;
        for external in [
            format!("sample.canvas.assets/../{leaf}"),
            format!("sample.canvas.assets/sub/{leaf}"),
            format!("sample.canvas.assets/..\\{leaf}"),
            format!("other.canvas.assets/{leaf}"),
            dir.path().join(&leaf).display().to_string(),
        ] {
            input.nodes[2].file = Some(external);
            save(&input)?;
            let error = store.import_with_assets(&path, &scope).unwrap_err();
            assert!(error.to_string().contains("No CT-exported"), "{error:#}");
        }
        input.nodes[2].file = Some(format!("sample.canvas.assets/{leaf}"));
        save(&input)?;
        assert!(store.import_with_assets(&path, &scope).is_err());
        fs::write(folder.join(&leaf), b"Wrong contents")?;
        let error = store.import_with_assets(&path, &scope).unwrap_err();
        assert!(format!("{error:#}").contains("do not match"));
        assert!(store.list()?.documents.is_empty());
        assert!(!store.assets().directory.exists());
        fs::write(folder.join(&leaf), image)?;
        let mut root: SceneFields = facet_json::from_str(&fs::read_to_string(&path)?)?;
        let mut nodes: Vec<SceneFields> = facet_json::from_str(root["nodes"].as_str())?;
        set(&mut nodes[2], "extension", &u64::MAX)?;
        set(&mut root, "nodes", &nodes)?;
        fs::write(&path, facet_json::to_string(&root)?)?;
        let shot = store.import_with_assets(&path, &scope)?;
        assert_eq!(shot.document.scene().files.len(), 1);
        let output = dir.path().join("moved.canvas");
        store.export(&shot, &output, false)?;
        let rewritten = fs::read_to_string(&output)?;
        assert!(rewritten.contains(&u64::MAX.to_string()));
        let reread: JsonCanvas = facet_json::from_str(&rewritten)?;
        assert_eq!(reread.edges, input.edges);
        assert!(
            reread.nodes[2]
                .file
                .as_deref()
                .unwrap()
                .starts_with("moved.canvas.assets/")
        );
        Ok(())
    })
}
