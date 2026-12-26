use super::*;
use cloud_terrastodon_excalidraw::ExcalidrawStrokeStyle;
use eframe::egui::Shape;

#[tokio::test]
async fn style_changes_paint_real_dashes_and_dots_and_undo_one_choice() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.act(CanvasAction::Path {
                kind: CanvasElementKind::Line,
                points: vec![[-180., 0.], [180., 0.]],
                curved: false,
                bind: false,
            });
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let original = canvas.editor.summary.revision.number;
            for (name, style) in [
                ("Dashed", ExcalidrawStrokeStyle::Dashed),
                ("Dotted", ExcalidrawStrokeStyle::Dotted),
            ] {
                let menu = canvas.menu_position("Style");
                canvas.click(menu);
                let choice = canvas.menu_position(name);
                canvas.click(choice);
                canvas.drain().await?;
                assert_eq!(
                    canvas.editor.doc.selected().unwrap().stroke_style,
                    Some(style)
                );
                let output = canvas.frame(Vec::new());
                let center = canvas.area.center();
                let on_line =
                    |pos: Pos2| (pos.y - center.y).abs() < 0.1 && (pos.x - center.x).abs() < 160.;
                let pieces = output
                    .shapes
                    .iter()
                    .filter(|part| match &part.shape {
                        Shape::LineSegment { points, .. }
                            if style == ExcalidrawStrokeStyle::Dashed =>
                        {
                            points.iter().copied().all(on_line)
                                && (points[0].distance(points[1]) - 10.5).abs() < 0.1
                        }
                        Shape::Circle(dot) if style == ExcalidrawStrokeStyle::Dotted => {
                            on_line(dot.center) && dot.radius < 2.
                        }
                        _ => false,
                    })
                    .count();
                assert!(pieces > 12, "Only {pieces} visible {name} marks");
            }
            assert_eq!(canvas.editor.summary.revision.number, original + 2);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().stroke_style,
                Some(ExcalidrawStrokeStyle::Dashed)
            );
            Ok(())
        })
        .await
}
