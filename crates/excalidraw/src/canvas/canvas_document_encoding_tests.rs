use super::CanvasDocument;
use crate::CanvasAction;
use crate::CanvasScene;
use crate::CanvasStore;
use eyre::Result;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

fn draft() -> Result<CanvasDocument> {
    CanvasDocument::open(CanvasScene::blank()?)?.apply(&[CanvasAction::Text {
        text: "Shared wording".into(),
        at: [20., 10.],
    }])
}

#[test]
fn a_saved_copy_shares_content_but_never_retains_another_editors_latest_scene() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let store = CanvasStore::new(temp.path().to_owned());
    let original = store.save_copy("Original".parse()?, &draft()?)?;
    let copy = store.save_copy("Independent".parse()?, &original.document)?;
    assert!(Arc::ptr_eq(&copy.document.scene, &original.document.scene));
    let later = store.apply(
        &copy,
        &[CanvasAction::Text {
            at: [0., 200.],
            text: "Private to copy".into(),
        }],
    )?;
    let branch = Arc::downgrade(&later.document.scene);
    drop(later);
    drop(copy);
    assert!(
        branch.upgrade().is_none(),
        "Original retained the other drawing's edit"
    );
    let wanted = facet_json::to_string(original.document.scene())?;
    assert_eq!(original.document.revision_json()?, wanted);
    assert_eq!(
        store.open(original.summary.id)?.document.scene(),
        original.document.scene()
    );
    Ok(())
}

#[test]
fn contention_falls_back_to_exact_bytes_and_a_poisoned_cache_can_recover() -> Result<()> {
    let doc = draft()?;
    let moved = doc.apply(&[CanvasAction::Move { delta: [45., -2.] }])?;
    let before = doc.revision_json()?;
    let after = facet_json::to_string(moved.scene())?;
    assert_ne!(after, before);
    let held = doc.encoding.lock().unwrap();
    let (send, receive) = mpsc::channel();
    let during = thread::scope(|scope| {
        scope.spawn(|| send.send(moved.revision_json()).unwrap());
        let value = receive.recv_timeout(Duration::from_secs(5));
        // A regression that takes a blocking lock must still let the worker exit.
        drop(held);
        value
    })??;
    assert_eq!(during, after);
    assert_eq!(doc.revision_json()?, before);
    let interrupted = thread::scope(|scope| {
        scope
            .spawn(|| {
                let _held = doc.encoding.lock().unwrap();
                panic!("Interrupted encoding");
            })
            .join()
    });
    assert!(interrupted.is_err());
    assert!(doc.encoding.is_poisoned());
    assert_eq!(moved.revision_json()?, after);
    assert!(
        !moved.encoding.is_poisoned(),
        "Every subsequent save would bypass the cache"
    );
    assert_eq!(doc.revision_json()?, before);
    Ok(())
}
