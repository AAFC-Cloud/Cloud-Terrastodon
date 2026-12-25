use super::*;
use crate::CanvasElementKind;
use crate::CanvasRect;
use crate::CanvasViewport;

#[test]
fn demo_drawing_history_and_roots_stay_in_the_selected_library() -> Result<()> {
    use uuid::Uuid;
    let dir = tempfile::tempdir()?;
    let base = CanvasStore::new(dir.path().to_owned());
    let selected = CloudTerrastodonAccountId::new(Uuid::new_v4());
    let other = CloudTerrastodonAccountId::new(Uuid::new_v4());
    let demo = base.clone().for_account(Some(selected));
    let doc = demo.create("Demo only".into(), None, CanvasScene::blank()?)?;
    demo.apply(&doc, &[box_action()])?;
    let root = tempfile::tempdir()?;
    demo.configure_folder(root.path(), true)?;
    let reopened = base.clone().for_account(Some(selected));
    assert_eq!(reopened.history(doc.summary.id)?.len(), 2);
    assert_eq!(reopened.folders()?.len(), 1);
    for account in [None, Some(other)] {
        let store = base.clone().for_account(account);
        assert!(store.list()?.is_empty());
        assert!(store.open(doc.summary.id).is_err());
        assert!(store.folders()?.is_empty());
        assert_ne!(store.assets().directory, demo.assets().directory);
    }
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
    let blank = store.create("Sample".into(), None, CanvasScene::blank()?)?;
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
    let viewed = store.apply(&two, &[CanvasAction::View { viewport: view }])?;
    assert_eq!(viewed.summary.revision, two.summary.revision);
    assert_eq!(store.list()?[0].viewport, view);
    let back = store.change_history(&store.open(id)?, CanvasHistoryAction::Undo)?;
    assert_eq!(back.summary.elements, 1);
    assert_eq!(back.document.viewport, view);
    let start = store.change_history(&back, CanvasHistoryAction::Undo)?;
    assert_eq!(start.summary.elements, 0);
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
fn stale_layout_cannot_replace_a_view_selection_or_drawing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = CanvasStore::new(dir.path().to_owned());
    let blank = store.create("Concurrent views".into(), None, CanvasScene::blank()?)?;
    let id = blank.summary.id;
    let mut resized = blank.document.clone();
    resized.viewport.size = [920., 480.];
    let held = store.lock(&blank.summary)?;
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
