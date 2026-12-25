use super::CanvasAction;
use super::CanvasAssetDigest;
use super::CanvasElementKind;
use super::CanvasIcon;
use super::CanvasImage;
use super::CanvasRaster;
use super::CanvasStore;
use super::JsonCanvas;
use crate::CanvasExportOptions;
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
    let key = CanvasIcon::search("strg acct")?[0].key;
    let icon = CanvasIcon::prepare(&source.assets(), key)?;
    let doc = photo.place(&base.document, [360., 175.], Some(160.0.try_into()?))?;
    let doc = photo.place(&doc, [560., 175.], Some(160.0.try_into()?))?;
    let doc = icon.place(&doc, [760., 175.], Some(80.0.try_into()?))?;
    let drawing = source.commit(&base, doc, "Images")?;
    let path = dir.path().join("Σ map.canvas");
    let receipt = CancellationToken::new().with_scope(|scope| {
        source.export(
            &drawing,
            &path,
            CanvasExportOptions {
                allow_lossy: true,
                ..Default::default()
            },
            &scope,
        )
    })?;
    let folder = receipt.assets.unwrap();
    assert_eq!(fs::read_dir(&folder)?.count(), 2);
    let original = fs::read_to_string(&path)?;
    let mut exported: JsonCanvas = facet_json::from_str(&original)?;
    let target = CanvasStore::new(dir.path().join("destination"));
    let plain = target.import(&path)?;
    assert!(plain.document.scene().files.is_empty());
    // Simulate a local editor with the file open for writing. The reader
    // still validates the bytes before publishing anything into the library.
    let drawing_writer = fs::OpenOptions::new().write(true).open(&path)?;
    let image_writer = fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join(exported.nodes[5].file.as_ref().unwrap()))?;
    let id = exported.nodes[5].id.clone();
    assert_eq!(
        plain
            .document
            .drawing()
            .element(&id)
            .unwrap()
            .reference
            .as_deref(),
        exported.nodes[5].file.as_deref()
    );
    CancellationToken::new().with_scope(|scope| {
        let restored = target.import_with_assets(&path, &scope)?;
        drop(drawing_writer);
        drop(image_writer);
        assert_eq!(fs::read_to_string(&path)?, original);
        let scene = restored.document.scene();
        assert_eq!(scene.files.len(), 2);
        let view = restored.document.drawing();
        for node in &exported.nodes[5..] {
            let element = view.element(&node.id).unwrap();
            assert_eq!(element.kind, CanvasElementKind::Image);
            assert_eq!(element.bounds, node.bounds());
            assert!(element.reference.as_deref().is_none());
        }
        let left = view.element(&id).unwrap();
        let right = view.element(&exported.nodes[6].id).unwrap();
        assert_eq!(left.file_id, right.file_id);
        let original_photo = scene.asset(left.file_id.as_ref().unwrap()).unwrap();
        assert_eq!(
            target.assets().read(original_photo.digest().unwrap())?,
            raster.png()?
        );
        assert_eq!(target.assets().read(icon.digest())?, key.svg()?.as_bytes());
        // These ordinary relative paths are still cards, even in this mode.
        assert_eq!(
            view.element(&exported.nodes[2].id)
                .unwrap()
                .reference
                .as_deref(),
            exported.nodes[2].file.as_deref()
        );
        let portable = dir.path().join("transfer.excalidraw");
        CancellationToken::new().with_scope(|scope| {
            target.export(&restored, &portable, CanvasExportOptions::default(), &scope)
        })?;
        let transported = target.import(&portable)?;
        let out = dir.path().join("renamed.canvas");
        let saved = CancellationToken::new().with_scope(|scope| {
            target.export(&transported, &out, CanvasExportOptions::default(), &scope)
        })?;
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
        let copy = duplicate.document.selected().unwrap();
        assert_eq!(copy.kind, CanvasElementKind::Image);
        let next = dir.path().join("duplicate.canvas");
        let receipt = CancellationToken::new().with_scope(|scope| {
            target.export(&duplicate, &next, CanvasExportOptions::default(), &scope)
        })?;
        assert_eq!(fs::read_dir(receipt.assets.unwrap())?.count(), 2);
        let saved: JsonCanvas = facet_json::from_str(&fs::read_to_string(&next)?)?;
        assert_eq!(saved.nodes.len(), revised.nodes.len() + 1);
        assert_eq!(saved.edges, revised.edges);
        let new = saved.nodes.last().unwrap();
        let original = &saved.nodes[5];
        assert_eq!(new.id, copy.id);
        assert_ne!(new.id, original.id);
        assert_eq!([new.x, new.y], [original.x + 10, original.y + 10]);
        assert_eq!(new.file, original.file);
        assert!(
            new.file
                .as_deref()
                .unwrap()
                .starts_with("duplicate.canvas.assets/")
        );
        let reread = target.import_with_assets(&next, &scope)?;
        assert_eq!(reread.document.scene().files.len(), 2);
        let view = reread.document.drawing();
        assert_eq!(
            view.element(&new.id).unwrap().file_id,
            view.element(&original.id).unwrap().file_id
        );
        Ok(())
    })
}

#[test]
fn a_different_folder_with_the_same_name_and_contents_cannot_supply_a_companion() -> Result<()> {
    use super::json_canvas_location::JsonCanvasLocation;
    use same_file::Handle;

    let dir = tempfile::tempdir()?;
    let first = dir.path().join("one/map.canvas.assets");
    let second = dir.path().join("two/map.canvas.assets");
    let image = CanvasRaster::from_rgba(2, 1, vec![122; 8])?.png()?;
    let file = format!("{}.png", CanvasAssetDigest::of(&image));
    for folder in [&first, &second] {
        fs::create_dir_all(folder)?;
        fs::write(folder.join(&file), &image)?;
    }
    let handle = Handle::from_file(JsonCanvasLocation::Directory.open(&first)?)?;
    let source = JsonCanvasLocation::Companion(&handle);
    source.open(&first.join(&file))?;
    assert!(source.open(&second.join(&file)).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = first.join("linked.png");
        symlink(second.join(&file), &link)?;
        assert!(source.open(&link).is_err());
        let alias = dir.path().join("link.canvas.assets");
        symlink(&first, &alias)?;
        assert!(JsonCanvasLocation::Directory.open(&alias).is_err());
    }
    Ok(())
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
        CancellationToken::new().with_scope(|scope| {
            store.export(&shot, &output, CanvasExportOptions::default(), &scope)
        })?;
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
