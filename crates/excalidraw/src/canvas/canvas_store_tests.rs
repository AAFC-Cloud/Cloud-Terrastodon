use super::*;
use crate::CanvasElementKind;
use crate::CanvasExportOptions;
use crate::CanvasImage;
use crate::CanvasRect;
use crate::CanvasViewport;
use teamy_cancellation::CancellationToken;

#[test]
fn demo_drawing_history_and_roots_stay_in_the_selected_library() -> Result<()> {
    use uuid::Uuid;
    let dir = tempfile::tempdir()?;
    let base = CanvasStore::new(dir.path().to_owned());
    let selected = CloudTerrastodonAccountId::new(Uuid::new_v4());
    let other = CloudTerrastodonAccountId::new(Uuid::new_v4());
    let demo = base.clone().for_account(Some(selected));
    let doc = demo.create("Demo only".parse()?, None, CanvasScene::blank()?)?;
    demo.apply(&doc, &[box_action()])?;
    let root = tempfile::tempdir()?;
    demo.configure_folder(root.path(), true)?;
    let reopened = base.clone().for_account(Some(selected));
    assert_eq!(reopened.history(doc.summary.id)?.len(), 2);
    assert_eq!(reopened.folders()?.len(), 1);
    for account in [None, Some(other)] {
        let store = base.clone().for_account(account);
        assert!(store.list()?.documents.is_empty());
        assert!(store.open(doc.summary.id).is_err());
        assert!(store.folders()?.is_empty());
        assert_ne!(store.assets().directory, demo.assets().directory);
    }
    Ok(())
}

#[test]
fn old_image_revisions_open_and_conflicting_payloads_fail_before_export() -> Result<()> {
    use crate::CanvasImageMime;
    use crate::interactive_scene_fields::SceneFields;
    use crate::interactive_scene_fields::set;
    use crate::interactive_scene_fields::string;

    let root = tempfile::tempdir()?;
    let store = CanvasStore::new(root.path().join("library"));
    let png = include_bytes!("../../tests/fixtures/excalidraw/smiley.png");
    let doc = CanvasDocument::open(CanvasScene::blank()?)?.insert_image(
        &store.assets(),
        png,
        CanvasImageMime::Png,
        CanvasRect::between([0., 0.], [64., 64.]),
    )?;
    let base = store.save_copy("Image".parse()?, &doc)?;
    let id = base.summary.id;
    let path = store.scene_path(id, 0);
    let mut scene: SceneFields = read(&path)?;
    let mut records: SceneFields = facet_json::from_str(scene["files"].as_str())?;
    let key = doc.selected().unwrap().file_id.as_ref().unwrap();
    let mut file: SceneFields = facet_json::from_str(records[key].as_str())?;
    let mut replace = |record: &SceneFields| -> Result<()> {
        set(&mut records, key, record)?;
        set(&mut scene, "files", &records)?;
        save(&path, &scene)
    };
    file.remove("opaque_data_url");
    replace(&file)?;
    let old = store.open(id)?;
    assert_eq!(old.document.scene(), doc.scene());
    let out = root.path().join("legacy.excalidraw");
    CancellationToken::new()
        .with_scope(|scope| store.export(&old, &out, CanvasExportOptions::default(), &scope))?;
    let restored = store.import(&out)?;
    assert_eq!(restored.document.scene(), doc.scene());

    let digest = file["digest"].clone();
    let mut invalid = file.clone();
    invalid.remove("prefix");
    replace(&invalid)?;
    assert!(store.open(id).is_err());
    let mut invalid = file.clone();
    invalid.insert("opaque_data_url".into(), digest);
    replace(&invalid)?;
    assert!(store.open(id).is_err());
    let mut invalid = file.clone();
    set(&mut invalid, "prefix", &"data:text/plain;base64")?;
    replace(&invalid)?;
    assert!(store.open(id).is_err());

    // An older unrecognized URL lives entirely in metadata. A second,
    // external copy would make it ambiguous which one to export.
    let url = "data:image/svg+xml,%3Csvg%2F%3E";
    let mut metadata: SceneFields = facet_json::from_str(file["metadata"].as_str())?;
    set(&mut metadata, "dataURL", &url)?;
    set(&mut file, "metadata", &metadata)?;
    replace(&file)?;
    assert!(store.open(id).is_err());
    file.remove("digest");
    file.remove("prefix");
    replace(&file)?;
    let preserved = store.open(id)?;
    let asset = preserved.document.scene().asset(key).unwrap();
    assert!(asset.digest().is_none());
    assert_eq!(
        string(&asset.portable(&store.assets())?, "dataURL").as_deref(),
        Some(url)
    );
    Ok(())
}

#[test]
fn one_damaged_head_leaves_other_drawings_available_and_reports_the_problem() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = CanvasStore::new(root.path().to_owned());
    let good = store.create("Editable".parse()?, None, CanvasScene::blank()?)?;
    let bad = store.create("Broken".parse()?, None, CanvasScene::blank()?)?;
    let path = store.document_dir(bad.summary.id).join("head.json");
    fs::write(&path, "{")?;
    let current = store.list()?;
    assert_eq!(current.documents, std::slice::from_ref(&good.summary));
    assert_eq!(current.errors.len(), 1);
    assert!(current.errors[0].contains(&bad.summary.id.to_string()));
    assert!(current.errors[0].contains("head.json"));
    assert_eq!(fs::read_to_string(&path)?, "{");
    store.apply(&good, &[box_action()])?;
    save(&path, &bad.summary)?;
    let recovered = store.list()?;
    assert!(recovered.errors.is_empty());
    assert_eq!(recovered.documents.len(), 2);
    Ok(())
}

#[test]
fn stale_selection_is_normalized_without_weakening_the_head_comparison() -> Result<()> {
    use crate::ExcalidrawElementId;
    let root = tempfile::tempdir()?;
    let store = CanvasStore::new(root.path().to_owned());
    let blank = store.create("Selection".parse()?, None, CanvasScene::blank()?)?;
    let drawn = store.apply(&blank, &[box_action()])?;
    let mut summary = drawn.summary;
    let original = summary.selection[0].clone();
    summary
        .selection
        .extend([ExcalidrawElementId("missing".into()), original.clone()]);
    save(&store.document_dir(summary.id).join("head.json"), &summary)?;
    let open = store.open(summary.id)?;
    assert_eq!(open.document.selection, [original]);
    assert_eq!(open.summary, summary);
    let moved = store.apply(&open, &[CanvasAction::Move { delta: [12., 5.] }])?;
    assert_eq!(moved.summary.selection, open.document.selection);
    assert!(store.apply(&open, &[box_action()]).is_err());
    Ok(())
}

#[test]
fn explicit_edits_wait_out_an_overlapping_layout_save() -> Result<()> {
    use std::sync::mpsc;
    use std::time::Duration;
    let root = tempfile::tempdir()?;
    let store = CanvasStore::new(root.path().to_owned());
    let doc = store.create("Wait for writer".parse()?, None, CanvasScene::blank()?)?;
    let held = store.lock_head(&doc.summary)?;
    let (started, start) = mpsc::sync_channel(0);
    let (finished, finish) = mpsc::sync_channel(1);
    let id = doc.summary.id;
    let writer = store.clone();
    let thread = std::thread::spawn(move || {
        started.send(()).unwrap();
        finished.send(writer.apply(&doc, &[box_action()])).unwrap();
    });
    start.recv()?;
    let early = finish.recv_timeout(Duration::from_millis(50));
    drop(held);
    thread.join().unwrap();
    assert!(matches!(early, Err(mpsc::RecvTimeoutError::Timeout)));
    let saved = finish.recv()??;
    assert_eq!(saved.summary.elements, 1);
    assert_eq!(store.summary(id)?, saved.summary);
    Ok(())
}

fn box_action() -> CanvasAction {
    CanvasAction::Shape {
        kind: CanvasElementKind::Rectangle,
        bounds: CanvasRect::between([0., 0.], [100., 80.]),
    }
}

#[test]
fn actions_are_atomic_and_restore_branches_across_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let blank = store.create("Sample".parse()?, None, CanvasScene::blank()?)?;
    let id = blank.summary.id;
    assert!(
        store
            .apply(
                &blank,
                &[
                    box_action(),
                    CanvasAction::SetText {
                        text: "wrong type".into()
                    }
                ]
            )
            .is_err()
    );
    assert_eq!(store.open(id)?.summary, blank.summary);
    let one = store.apply(&blank, &[box_action()])?;
    assert!(store.apply(&blank, &[box_action()]).is_err());
    let two = store.apply(&one, &[CanvasAction::Duplicate { delta: [300., 0.] }])?;
    let view = CanvasViewport {
        center: [333., 40.],
        zoom: 2.,
        size: [300., 200.],
    };
    let viewed = store.apply(
        &two,
        &[
            CanvasAction::SelectAll,
            CanvasAction::View { viewport: view },
        ],
    )?;
    assert_eq!(viewed.summary.revision, two.summary.revision);
    assert_eq!(store.list()?.documents[0].viewport, view);
    let back = store.change_history(&store.open(id)?, CanvasHistoryAction::Undo)?;
    assert_eq!(back.summary.elements, 1);
    assert_eq!(back.document.viewport, view);
    assert_eq!(back.document.selection, one.document.selection);
    assert_eq!(store.open(id)?.document.selection, one.document.selection);
    let start = store.change_history(&back, CanvasHistoryAction::Undo)?;
    assert_eq!(start.summary.elements, 0);
    assert!(start.document.selection.is_empty());
    store.change_history(&start, CanvasHistoryAction::Redo)?;
    let forward = store.change_history(&store.open(id)?, CanvasHistoryAction::Redo)?;
    assert!(forward.document.same_content(&two.document));
    let back = store.change_history(&forward, CanvasHistoryAction::Undo)?;
    let branch = store.apply(&back, &[CanvasAction::SelectAll, CanvasAction::Delete])?;
    assert!(
        store
            .change_history(&branch, CanvasHistoryAction::Redo)
            .is_err()
    );
    let inspection = store.open_at(id, Some(2))?;
    assert_eq!(inspection.summary.revision, two.summary.revision);
    assert_eq!(inspection.summary.elements, 2);
    assert_eq!(inspection.document.viewport, view);
    assert!(inspection.document.same_content(&two.document));
    assert!(inspection.document.selection.is_empty());
    assert!(store.apply(&inspection, &[box_action()]).is_err());
    assert!(
        store
            .open_at(id, Some(branch.summary.revision.number + 1))
            .is_err()
    );
    assert_eq!(store.open(id)?.summary, branch.summary);
    let restored = store.change_history(&branch, CanvasHistoryAction::Restore(2))?;
    assert!(restored.document.same_content(&two.document));
    assert_eq!(store.history(id)?.len(), 10);
    Ok(())
}

#[test]
fn renaming_preserves_source_history_and_the_latest_pane_layout() -> Result<()> {
    let root = tempfile::tempdir()?;
    let store = CanvasStore::new(root.path().join("library"));
    let path = root.path().join("source.excalidraw");
    let json = CanvasScene::blank()?.excalidraw_json(&store.assets())?;
    fs::write(&path, &json)?;
    let base = store.import(&path)?;
    let id = base.summary.id;
    let edited = store.apply(&base, &[box_action()])?;
    let history = store.history(id)?;
    let mut resized = edited.document.clone();
    resized.viewport.size = [940., 540.];
    let latest = store.save_editor_view(&edited, resized)?;
    assert!(store.rename(&base.summary, "stale".parse()?).is_err());
    let updated = store.rename(&edited.summary, "  Delivery plan  ".parse()?)?;
    let mut expected = latest.summary;
    expected.title = "Delivery plan".parse()?;
    assert_eq!(updated, expected);
    assert_eq!(store.list()?.documents, [expected]);
    assert_eq!(store.history(id)?, history);
    assert!(store.apply(&edited, &[box_action()]).is_err());
    assert!(store.rename(&edited.summary, "outdated".parse()?).is_err());
    let mut late = edited.document.clone();
    late.viewport.size = [720., 410.];
    store.save_editor_view(&edited, late)?;
    assert_eq!(store.summary(id)?, updated);
    let renamed = store.open(id)?;
    assert_eq!(renamed.summary, updated);
    assert_eq!(renamed.document.scene(), edited.document.scene());
    let undone = store.change_history(&renamed, CanvasHistoryAction::Undo)?;
    assert_eq!(undone.document.scene(), base.document.scene());
    assert_eq!(undone.summary.title, updated.title);
    let again = store.rename(&undone.summary, "Dispatch".parse()?)?;
    assert_eq!(again.revision, undone.summary.revision);
    let redone = store.change_history(&store.open(id)?, CanvasHistoryAction::Redo)?;
    assert_eq!(redone.summary.title, again.title);
    assert_eq!(redone.document.scene(), edited.document.scene());
    assert_eq!(fs::read_to_string(&path)?, json);
    Ok(())
}

#[test]
fn stale_layout_cannot_replace_a_view_selection_or_drawing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let blank = store.create("Concurrent views".parse()?, None, CanvasScene::blank()?)?;
    let id = blank.summary.id;
    let mut resized = blank.document.clone();
    resized.viewport.size = [920., 480.];
    let held = store.lock_head(&blank.summary)?;
    store.save_editor_view(&blank, resized.clone())?;
    drop(held);
    assert_eq!(store.summary(id)?, blank.summary);

    let layout = store.save_editor_view(&blank, resized.clone())?;
    assert_eq!(store.summary(id)?.viewport.size, [920., 480.]);
    assert!(layout.summary.same_head(&blank.summary));
    let mut viewport = blank.document.viewport;
    viewport.center = [97., 51.];
    viewport.zoom = 1.35;
    let panned = store.apply(&blank, &[CanvasAction::View { viewport }])?;
    assert!(!layout.summary.same_head(&panned.summary));
    let ignored = store.save_editor_view(&layout, resized.clone())?;
    assert_eq!(ignored.summary, layout.summary);
    assert_eq!(store.summary(id)?, panned.summary);
    let mut real_pan = resized.clone();
    real_pan.viewport.center = [9., 22.];
    assert!(store.save_editor_view(&layout, real_pan).is_err());

    let edited = store.apply(&panned, &[box_action()])?;
    store.save_editor_view(&ignored, resized)?;
    assert_eq!(store.summary(id)?, edited.summary);
    assert!(store.apply(&ignored, &[box_action()]).is_err());
    assert!(
        store
            .save_editor_view(&ignored, edited.document.clone())
            .is_err()
    );
    let cleared = store.apply(&edited, &[CanvasAction::Select { ids: vec![] }])?;
    let mut late = edited.document.clone();
    late.viewport.size = [610., 310.];
    store.save_editor_view(&edited, late)?;
    assert_eq!(store.summary(id)?, cleared.summary);
    Ok(())
}

#[test]
fn reverse_curved_arrow_hit_test_and_edit_survive_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let assets = CanvasStore::new(dir.path().to_owned()).assets();
    let original = CanvasDocument::open(CanvasScene::blank()?)?;
    let points = vec![[200., 50.], [90., -50.], [30., 70.]];
    let add = CanvasAction::Path {
        kind: CanvasElementKind::Arrow,
        points,
        curved: true,
        bind: false,
    };
    let wire = facet_json::to_string(&vec![add])?;
    let inserted = original.apply(&facet_json::from_str::<Vec<CanvasAction>>(&wire)?)?;
    let arrow = inserted.selected().unwrap();
    assert_eq!(arrow.bounds.x, 30.);
    assert!(arrow.hit([90., -50.], 2.));
    assert!(!arrow.hit([200., -50.], 2.));
    assert!(arrow.path().len() > 3);
    let moved = inserted.apply(&[
        CanvasAction::Move { delta: [-10., 10.] },
        CanvasAction::SetPoint {
            index: 2,
            at: [4., 22.],
            bind: false,
        },
    ])?;
    let json = moved.scene().excalidraw_json(&assets)?;
    let exported = CanvasDocument::open(CanvasScene::import_excalidraw(&json, &assets)?)?;
    assert_eq!(
        exported.drawing().elements[0].points,
        [[190., 60.], [80., -40.], [4., 22.]]
    );
    assert!(exported.drawing().elements[0].rounded);
    Ok(())
}

#[test]
fn alternate_branches_publish_complete_independent_snapshots() -> Result<()> {
    use crate::CanvasImageMime;
    use crate::CanvasLayerMove;
    use crate::interactive_scene_fields::set;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let mut scene = CanvasScene::blank()?;
    set(&mut scene.header, "unknown", &u64::MAX)?;
    let origin = CanvasDocument::open(scene)?.apply(&[
        box_action(),
        CanvasAction::Label {
            text: "A \"quoted\" label 🪴".into(),
        },
    ])?;
    let branch = origin.insert_image(
        &store.assets(),
        include_bytes!("../../tests/fixtures/excalidraw/smiley.png"),
        CanvasImageMime::Png,
        CanvasRect::between([200., 30.], [264., 94.]),
    )?;
    let back = branch.apply(&[CanvasAction::Layer {
        direction: CanvasLayerMove::Back,
    }])?;
    let shorter = origin.apply(&[CanvasAction::Delete])?;
    let edited = origin.apply(&[CanvasAction::Move { delta: [20., -17.] }])?;

    let mut current = store.save_copy("Branches".parse()?, &origin)?;
    let id = current.summary.id;
    let history = [&origin, &branch, &back, &shorter, &edited, &branch, &origin];
    for (i, next) in history.into_iter().enumerate().skip(1) {
        current = store.commit(&current, next.clone(), "Switch branch")?;
        assert_eq!(current.summary.revision.number, i as u64);
    }
    for (i, snapshot) in history.into_iter().enumerate() {
        let raw = fs::read_to_string(store.scene_path(id, i as u64))?;
        assert_eq!(raw, facet_json::to_string(snapshot.scene())?);
        let opened = store.open_at(id, Some(i as u64))?;
        assert_eq!(opened.document.scene(), snapshot.scene());
        assert_eq!(opened.document.drawing(), snapshot.drawing());
    }
    Ok(())
}

fn for_image_counts(
    mut measure: impl FnMut(u32, CanvasDocument, &CanvasImage) -> Result<()>,
) -> Result<()> {
    use crate::CanvasImageMime;
    use crate::CanvasRaster;

    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let assets = store.assets();
    let mut scene = CanvasScene::blank()?;
    let image = |n: u32| {
        let [r, g, b, _] = n.to_le_bytes();
        CanvasImage::paste(&assets, &CanvasRaster::from_rgba(1, 1, vec![r, g, b, 255])?)
    };
    let next = image(0)?;
    for n in 1..=1024 {
        let source = image(n)?;
        let x = f64::from(n) * 820.;
        let bounds = CanvasRect::between([x, 0.], [x + 800., 450.]);
        let fields = scene.image_record(
            *source.digest(),
            CanvasImageMime::Png,
            Some(source.size()),
            bounds,
        )?;
        scene.elements.push(fields.into());
        if ![1, 16, 64, 256, 1024].contains(&n) {
            continue;
        }
        let doc = CanvasDocument::open(scene.clone())?;
        measure(n, doc, &next)?;
    }
    Ok(())
}

/// Isolate revision cost from 4K encoding. Each prepared image has a
/// distinct, valid one-pixel PNG with the same metadata shape as a paste.
#[test]
#[ignore = "Measure editing and saving complete managed revisions. See docs/native-canvas.md."]
fn measure_managed_image_revisions() -> Result<()> {
    use std::hint::black_box;
    use std::time::Instant;

    let temp = tempfile::tempdir()?;
    let ms = |start: Instant| start.elapsed().as_secs_f64() * 1000.;
    for_image_counts(|n, doc, next| {
        let json = facet_json::to_string(doc.scene())?;
        let path = temp.path().join("scene.json");
        let mut placement = Vec::new();
        let mut encoding = Vec::new();
        let mut saving = Vec::new();
        let mut reopening = Vec::new();
        let mut release = Vec::new();
        // Measure a real edit of an already saved document. Each placement
        // has a new element ID. The previous snapshot stays unchanged.
        let start = Instant::now();
        save_scene(&path, &doc)?;
        let initial = ms(start);
        assert_eq!(fs::read(&path)?, json.as_bytes());
        for _ in 0..9 {
            let start = Instant::now();
            let placed = next.place(&doc, [0., 0.], None)?;
            placement.push(ms(start));
            assert_eq!(placed.drawing().elements.len(), n as usize + 1);
            let start = Instant::now();
            save_scene(&path, &placed)?;
            saving.push(ms(start));

            let start = Instant::now();
            let encoded = facet_json::to_string(black_box(placed.scene()))?;
            encoding.push(ms(start));
            assert_eq!(fs::read(&path)?, encoded.as_bytes());
            let start = Instant::now();
            let loaded = CanvasDocument::open(read(&path)?)?;
            reopening.push(ms(start));
            assert_eq!(loaded.scene(), placed.scene());
            assert_eq!(loaded.drawing(), placed.drawing());
            let start = Instant::now();
            drop(placed);
            release.push(ms(start));
        }
        assert_eq!(json, facet_json::to_string(doc.scene())?);
        let median = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        println!(
            "CTCANVAS managed={n} scene_bytes={} initial_ms={initial:.3} placement_ms={:.3} \
             release_ms={:.3} facet_json_ms={:.3} save_ms={:.3} reopen_ms={:.3}",
            json.len(),
            median(placement),
            median(release),
            median(encoding),
            median(saving),
            median(reopening)
        );
        Ok(())
    })
}

/// Geometry-only costs on the UI thread, separated from image encoding,
/// rendering and persistence. Validate every result against a full read.
#[test]
#[ignore = "Measure editor latency on synthetic drawings. See docs/native-canvas.md."]
fn measure_drawing_edits() -> Result<()> {
    use crate::CanvasDrawing;
    use crate::CanvasLayerMove;
    use crate::JsonCanvas;
    use std::time::Instant;

    let imported = JsonCanvas::import(include_str!(
        "../../tests/fixtures/jsoncanvas/sample.canvas"
    ))?;
    for_image_counts(|n, doc, _| {
        // One ordinary JSON Canvas edge should not make movement reparse a
        // thousand unrelated photographs. Use the official connected sample.
        let mut mixed = doc.scene().clone();
        mixed.elements.extend(imported.elements.iter().cloned());
        let mixed = CanvasDocument::open(mixed)?;
        let edge = mixed
            .drawing()
            .elements
            .iter()
            .find(|item| item.json_edge)
            .unwrap();
        let node = edge.bindings[0].as_ref().unwrap().element_id.clone();
        let mixed = mixed.apply(&[CanvasAction::Select { ids: vec![node] }])?;
        let with_box = doc.apply(&[box_action()])?;
        let photo = with_box.apply(&[CanvasAction::Select {
            ids: vec![doc.drawing().elements[0].id.clone()],
        }])?;
        let all = with_box.apply(&[CanvasAction::SelectAll])?;
        let arrow = CanvasAction::Path {
            kind: CanvasElementKind::Arrow,
            points: vec![[106., 40.], [814., 225.]],
            bind: true,
            curved: false,
        };
        let singles = [
            ("shape", &doc, box_action()),
            (
                "label",
                &with_box,
                CanvasAction::Label {
                    text: "Request".into(),
                },
            ),
            ("arrow", &with_box, arrow),
            ("move", &photo, CanvasAction::Move { delta: [-1., 10.] }),
            ("last", &with_box, CanvasAction::Move { delta: [1., -2.] }),
            ("mixed", &mixed, CanvasAction::Move { delta: [20., -30.] }),
            ("all", &all, CanvasAction::Move { delta: [60., 40.] }),
            ("delete", &photo, CanvasAction::Delete),
            (
                "reorder",
                &photo,
                CanvasAction::Layer {
                    direction: CanvasLayerMove::Front,
                },
            ),
        ];
        // Group a sheet, add a separate annotation and position it as
        // one CLI transaction. Earlier actions must not keep forcing a
        // full read of every new group while editing just the annotation.
        let batch = vec![
            CanvasAction::Group,
            box_action(),
            CanvasAction::Label {
                text: "Summary".into(),
            },
            CanvasAction::Move { delta: [420., 40.] },
        ];
        for (case, base, actions) in singles
            .into_iter()
            .map(|(name, base, action)| (name, base, vec![action]))
            .chain([("batch", &all, batch)])
        {
            let mut apply = vec![];
            let mut compare = vec![];
            for _ in 0..9 {
                let start = Instant::now();
                let changed = base.apply(&actions)?;
                apply.push(start.elapsed().as_secs_f64() * 1000.);
                let start = Instant::now();
                let same = base.same_content(&changed);
                compare.push(start.elapsed().as_secs_f64() * 1000.);
                assert!(!same);
                if case == "batch" {
                    assert_eq!(changed.selected().unwrap().bounds.x, 420.);
                    assert_eq!(changed.find_text("Summary").len(), 1);
                    assert!(
                        changed.drawing().elements[..n as usize]
                            .iter()
                            .all(|image| image.group_ids.len() == 1)
                    );
                }
                if case == "arrow" {
                    assert!(
                        changed
                            .selected()
                            .unwrap()
                            .bindings
                            .iter()
                            .all(Option::is_some)
                    );
                }
                assert_eq!(*changed.drawing(), CanvasDrawing::read(changed.scene())?);
            }
            apply.sort_by(f64::total_cmp);
            compare.sort_by(f64::total_cmp);
            println!(
                "CTCANVAS placements={n} edit={case} apply_ms={:.3} compare_ms={:.3}",
                apply[apply.len() / 2],
                compare[compare.len() / 2]
            );
        }
        Ok(())
    })
}
