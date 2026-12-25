use super::*;
use crate::canvas::canvas_dialog::CanvasDialog;
use cloud_terrastodon_excalidraw::JsonCanvas;
use std::path::Path;

fn world(canvas: &Drawing, point: [f64; 2]) -> Pos2 {
    let [x, y] = canvas.editor.doc.viewport.screen(point);
    canvas.area.min + vec2(x as f32, y as f32)
}

#[tokio::test]
async fn selecting_a_group_heading_and_curved_edge_edits_only_their_captions() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../excalidraw/tests/fixtures/jsoncanvas/sample.canvas");
            let input = std::fs::read_to_string(&path)?;
            let source: JsonCanvas = facet_json::from_str(&input)?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(dir.path().to_owned()))?;
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let snapshot = canvas.worker.store.import(&path)?;
            let id = snapshot.summary.id;
            canvas.editor = CanvasEditor::new(snapshot);
            canvas.frame(vec![]);
            canvas.key(Key::Num1, Modifiers::SHIFT);
            canvas.frame(vec![]);
            let group = &source.nodes[0];
            let edge = &source.edges[0];
            let arrow = canvas.editor.doc.drawing().element(&edge.id).unwrap();
            let route = arrow.path();
            let middle = route[route.len() / 2];
            for (target, point, title) in [
                (
                    &group.id,
                    [group.x as f64 + 32., group.y as f64 - 14.],
                    "Architecture",
                ),
                (&edge.id, middle, "Read"),
            ] {
                canvas.click(world(&canvas, point));
                assert_eq!(&canvas.editor.doc.selected().unwrap().id, target);
                canvas.key(Key::Enter, Modifiers::NONE);
                assert!(matches!(
                    canvas.editor.dialog,
                    Some(CanvasDialog::Text { edit: true, .. })
                ));
                canvas.key(Key::A, Modifiers::COMMAND);
                canvas.frame(vec![Event::Text(title.into())]);
                canvas.key(Key::Enter, Modifiers::NONE);
                canvas.frame(vec![]);
                assert_eq!(
                    canvas.editor.doc.selected().unwrap().text.as_deref(),
                    Some(title)
                );
            }
            // Viewing the shorter preview must not replace the original Markdown.
            let links = &source.nodes[3];
            let center = canvas
                .editor
                .doc
                .drawing()
                .element(&links.id)
                .unwrap()
                .bounds
                .center();
            canvas.click(world(&canvas, center));
            canvas.key(Key::Enter, Modifiers::NONE);
            let Some(CanvasDialog::Text {
                value, edit: true, ..
            }) = &canvas.editor.dialog
            else {
                eyre::bail!("Expected the original text in the editor");
            };
            assert_eq!(Some(value), links.text.as_ref());
            canvas.key(Key::Escape, Modifiers::NONE);
            canvas.frame(vec![]);
            canvas.editor.flush_view(&canvas.worker);
            canvas.drain().await?;
            let store = &canvas.worker.store;
            let out = dir.path().join("captions.canvas");
            store.export(&store.open(id)?, &out, false)?;
            let project: JsonCanvas = facet_json::from_str(&std::fs::read_to_string(&out)?)?;
            assert_eq!(project.nodes[0].label.as_deref(), Some("Architecture"));
            assert_eq!(project.edges[0].label.as_deref(), Some("Read"));
            assert_eq!(project.nodes[3], *links);
            assert_eq!(store.history(id)?.len(), 3);
            assert_eq!(std::fs::read_to_string(path)?, input);
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}
