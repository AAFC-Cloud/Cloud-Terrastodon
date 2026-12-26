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

#[tokio::test]
async fn wide_translucent_dashes_have_one_stroke_per_run_even_across_a_corner() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.actions(&[
                CanvasAction::Path {
                    kind: CanvasElementKind::Line,
                    points: vec![[-100., 0.], [-48., 0.], [-48., 100.]],
                    curved: false,
                    bind: false,
                },
                CanvasAction::Style {
                    stroke: Some("#000000".into()),
                    fill: None,
                    weight: Some(8.),
                    pattern: Some(ExcalidrawStrokeStyle::Dashed),
                    rounded: None,
                    opacity: Some(50u8.try_into()?),
                },
            ]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let output = canvas.frame(Vec::new());
            let origin = canvas.area.center();
            let mut straight = 0;
            let mut joined = 0;
            // The third dash spans the corner. Painting two extended
            // segments here would stack alpha over the same four pixels.
            for part in output.shapes {
                match part.shape {
                    Shape::LineSegment { points, stroke }
                        if (stroke.width - 8.5).abs() < 0.001
                            && (points[0].distance(points[1]) - 16.5).abs() < 0.001 =>
                    {
                        straight += 1;
                    }
                    Shape::Path(path)
                        if path.points.len() == 3
                            && path.points[1].distance(origin + eframe::egui::vec2(-48., 0.))
                                < 0.01
                            && (path.stroke.width - 8.5).abs() < 0.001 =>
                    {
                        joined += 1;
                    }
                    _ => {}
                }
            }
            assert!(straight >= 5, "Only {straight} full-length dashes");
            assert_eq!(joined, 1);
            Ok(())
        })
        .await
}
