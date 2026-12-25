use super::*;
use crate::CanvasAction;
use crate::CanvasAssets;
use crate::CanvasClipboard;
use crate::CanvasDocument;
use crate::CanvasHistoryAction;
use crate::CanvasImage;
use crate::CanvasImageMime;
use crate::CanvasRaster;
use crate::CanvasRect;
use crate::CanvasScene;
use crate::CanvasStore;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use std::fs;
use std::io::SeekFrom;
use std::io::Write;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationToken;

/// Distinct incompressible pixels exercise multiple buffer refills per
/// string. A real small PNG shares the same prefix and stays inline.
fn drawing(assets: &CanvasAssets) -> Result<CanvasDocument> {
    let mut doc = CanvasDocument::open(CanvasScene::blank()?)?;
    for seed in 0..3 {
        let mut rgba = vec![0; 192 * 160 * 4];
        blake3::Hasher::new()
            .update(&[seed])
            .finalize_xof()
            .fill(&mut rgba);
        let pixels = CanvasRaster::from_rgba(192, 160, rgba)?;
        let image = CanvasImage::paste(assets, &pixels)?;
        doc = image.place(&doc, [f64::from(seed) * 300., 60.], None)?;
    }
    let doc = doc.insert_image(
        assets,
        include_bytes!("../../tests/fixtures/excalidraw/smiley.png"),
        CanvasImageMime::Png,
        CanvasRect::between([800., 0.], [840., 40.]),
    )?;
    doc.apply(&[CanvasAction::SelectAll])
}

#[test]
fn file_backed_images_keep_the_right_bytes_across_discovery_import_and_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("source")).assets();
    let store = CanvasStore::new(dir.path().join("destination"));
    let mut scene = drawing(&assets)?.scene().clone();
    let escaped = "a real \"quote\", tailing slash \\, snow 雪 and a final \\\\";
    set(&mut scene.header, "future", &escaped)?;
    let json = scene.excalidraw_json(&assets)?;
    let original = format!("\u{feff} \n {json}\r\n");
    let root = dir.path().join("selected");
    fs::create_dir(&root)?;
    let path = root.join("board.json");
    fs::write(&path, &original)?;
    let input = CanvasPortableJson::open(&path, None)?;
    assert_eq!(input.images.len(), 3);
    assert!(input.as_str().len() < READ_SIZE);
    let from_file = CanvasScene::read_excalidraw(&input, &store.assets(), None)?;
    assert_eq!(
        from_file,
        CanvasScene::import_excalidraw(&original, &assets)?
    );
    assert_eq!(
        string(&from_file.header, "future").as_deref(),
        Some(escaped)
    );
    assert_eq!(from_file.excalidraw_json(&store.assets())?, json);

    let discovery = CanvasStore::new(dir.path().join("scan"));
    discovery.configure_folder(&root, true)?;
    CancellationToken::new().with_scope(|scope| {
        let found = discovery.discover(&scope)?;
        assert_eq!(found.files.len(), 1, "{:?}", found.errors);
        assert!(!discovery.assets().directory.exists());
        let imported = store.import_scoped(&path, &scope)?;
        assert_eq!(imported.document.scene(), &from_file);
        assert_eq!(fs::read_to_string(&path)?, original);
        Ok(())
    })
}

#[test]
fn a_selection_file_can_paste_multiple_large_images_as_one_undoable_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("source")).assets();
    let store = CanvasStore::new(dir.path().join("destination"));
    let doc = drawing(&assets)?;
    let text = CanvasClipboard::copy(&doc)?.to_text(&assets)?;
    let path = dir.path().join("transfer.json");
    fs::write(&path, &text)?;
    assert_eq!(CanvasPortableJson::open(&path, None)?.images.len(), 3);
    let base = store.create("Destination".parse()?, None, CanvasScene::blank()?)?;
    let pasted = CancellationToken::new()
        .with_scope(|scope| store.paste_elements_from_file(&base, &path, [50., 70.], &scope))?;
    let scene = pasted.document.scene();
    assert_eq!(scene.elements.len(), 4);
    assert_eq!(scene.files.len(), 4);
    for (id, file) in &doc.scene().files {
        let digest = file.digest().unwrap();
        assert_eq!(scene.asset(id).unwrap().digest(), Some(digest));
        assert_eq!(store.assets().read(digest)?, assets.read(digest)?);
    }
    let undone = store.change_history(&pasted, CanvasHistoryAction::Undo)?;
    assert_eq!(undone.document.scene(), base.document.scene());
    let redone = store.change_history(&undone, CanvasHistoryAction::Redo)?;
    assert_eq!(redone.document.scene(), scene);
    assert_eq!(fs::read_to_string(&path)?, text);
    Ok(())
}

#[test]
fn lookalikes_in_future_fields_or_keys_do_not_become_file_references() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("source")).assets();
    let doc = drawing(&assets)?;
    let id = doc.drawing().elements[0].file_id.as_ref().unwrap();
    let record = doc.scene().asset(id).unwrap().portable(&assets)?;
    let asset = string(&record, "dataURL").unwrap();
    assert!(asset.len() > READ_SIZE);
    let path = dir.path().join("metadata.excalidraw");
    for (key, value) in [("future", asset.as_str()), (asset.as_str(), "other")] {
        let mut scene = doc.scene().clone();
        set(&mut scene.header, key, &value)?;
        let json = scene.excalidraw_json(&assets)?;
        fs::write(&path, &json)?;
        let input = CanvasPortableJson::open(&path, None)?;
        assert!(input.images.is_empty());
        assert_eq!(input.as_str(), json);
        let read = CanvasScene::read_excalidraw(&input, &assets, None)?;
        assert_eq!(string(&read.header, key).as_deref(), Some(value));
        CancellationToken::new().with_scope(|scope| {
            assert_eq!(CanvasPortableJson::visible_count(&path, &scope)?, Some(4));
            eyre::Ok(())
        })?;
    }

    // A future representation that does not use the files object must
    // reach the ordinary scene parser with all its bytes intact.
    let mut header = doc.scene().header.clone();
    set(&mut header, "files", &[asset])?;
    let json = facet_json::to_string(&header)?;
    fs::write(&path, &json)?;
    let input = CanvasPortableJson::open(&path, None)?;
    assert!(input.images.is_empty());
    assert_eq!(input.as_str(), json);
    Ok(())
}

#[test]
fn escaped_payloads_and_broken_images_follow_the_normal_decoder() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("source")).assets();
    let store = CanvasStore::new(dir.path().join("destination"));
    let path = dir.path().join("board.excalidraw");
    let doc = drawing(&assets)?;
    let json = doc.scene().excalidraw_json(&assets)?;
    let wrapped = json.replace(";base64,", ";base64,\\r\\n");
    fs::write(&path, &wrapped)?;
    let input = CanvasPortableJson::open(&path, None)?;
    assert!(input.images.is_empty());
    assert_eq!(input.as_str(), wrapped);
    let imported = CanvasScene::read_excalidraw(&input, &store.assets(), None)?;
    assert_eq!(imported.excalidraw_json(&store.assets())?, json);

    let broken = json.replace(";base64,", ";base64,!");
    fs::write(&path, &broken)?;
    let error = store.import(&path).unwrap_err();
    assert!(format!("{error:#}").contains("Invalid base64 image"));
    assert!(store.list()?.documents.is_empty());
    assert_eq!(fs::read_to_string(&path)?, broken);
    Ok(())
}

/// Request cancellation from the read itself. The next chunk must never
/// be requested even though the first chunk had no closing quote or EOF.
struct CancelAfterChunk<'a> {
    source: &'a [u8],
    scope: &'a CancellationScope,
}

impl Read for CancelAfterChunk<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        assert!(
            self.source.len() > READ_SIZE,
            "Read continued after cancellation"
        );
        let read = self.source.read(out)?;
        if self.source.len() <= READ_SIZE {
            self.scope.request_cancel("Cancel during a long string");
        }
        Ok(read)
    }
}

#[test]
fn scanning_and_preserving_opaque_metadata_stop_during_long_reads() -> Result<()> {
    let bytes = vec![b'a'; READ_SIZE * 2];
    for scan in [true, false] {
        CancellationToken::new().with_scope(|scope| {
            let input = CancelAfterChunk {
                source: &bytes,
                scope: &scope,
            };
            let error = if scan {
                let input = BufReader::with_capacity(READ_SIZE, input);
                CanvasPortableJson::compact(input, Some(&scope), |_, _, _| {}).unwrap_err()
            } else {
                read_text(input, Some(&scope)).unwrap_err()
            };
            assert!(
                error.downcast_ref::<CancellationError>().is_some(),
                "{error:#}"
            );
            eyre::Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn escaped_quotes_on_a_read_boundary_keep_the_following_file_offsets() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("source")).assets();
    let mut scene = drawing(&assets)?.scene().clone();
    let escaped = format!("{}\"{}", "x".repeat(READ_SIZE - 1), "雪".repeat(READ_SIZE));
    set(&mut scene.header, "future", &escaped)?;
    let json = scene.excalidraw_json(&assets)?;
    let path = dir.path().join("boundary.excalidraw");
    fs::write(&path, &json)?;
    let input = CanvasPortableJson::open(&path, None)?;
    assert_eq!(input.images.len(), 3);
    let restored = CanvasScene::read_excalidraw(&input, &assets, None)?;
    assert_eq!(restored.excalidraw_json(&assets)?, json);

    // Truncation between indexing and extraction must fail, even if the
    // in-memory scene and all three image records remain syntactically valid.
    File::options().write(true).open(&path)?.set_len(0)?;
    let error = CanvasScene::read_excalidraw(&input, &assets, None).unwrap_err();
    assert!(format!("{error:#}").contains("Reading the original image data URL"));
    Ok(())
}

#[test]
fn cancellation_and_in_place_file_changes_never_mix_two_versions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().join("source")).assets();
    let path = dir.path().join("changing.excalidraw");
    let doc = drawing(&assets)?;
    let json = doc.scene().excalidraw_json(&assets)?;
    fs::write(&path, &json)?;
    CancellationToken::new().with_scope(|scope| {
        scope.request_cancel("Cancel before indexing");
        let result = CanvasPortableJson::open(&path, Some(&scope));
        assert!(
            result
                .err()
                .unwrap()
                .downcast_ref::<CancellationError>()
                .is_some()
        );
        eyre::Ok(())
    })?;
    let input = CanvasPortableJson::open(&path, None)?;
    assert_eq!(input.images.len(), 3);
    CancellationToken::new().with_scope(|scope| {
        scope.request_cancel("Cancel after indexing");
        let image = input.images.values().next().unwrap();
        let error = image
            .read(input.source.as_ref().unwrap(), Some(&scope))
            .unwrap_err();
        assert!(
            error.downcast_ref::<CancellationError>().is_some(),
            "{error:#}"
        );
        eyre::Ok(())
    })?;
    let mut file = File::options().write(true).open(&path)?;
    for (start, _) in json.match_indices(";base64,") {
        let at = start + ";base64,".len();
        file.seek(SeekFrom::Start(at as u64))?;
        file.write_all(if json.as_bytes()[at] == b'A' {
            b"B"
        } else {
            b"A"
        })?;
    }
    drop(file);
    let error = CanvasScene::read_excalidraw(&input, &assets, None).unwrap_err();
    assert!(format!("{error:#}").contains("Image data changed"));
    Ok(())
}
