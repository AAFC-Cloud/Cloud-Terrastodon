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
async fn a_dot_straddling_a_path_vertex_stays_round() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            // The fifth dot starts at 44 and turns halfway through its 1.5-unit run.
            canvas.editor.actions(&[
                CanvasAction::Path {
                    kind: CanvasElementKind::Line,
                    points: vec![[-100., 0.], [-55.25, 0.], [-55.25, 100.]],
                    curved: false,
                    bind: false,
                },
                CanvasAction::Style {
                    stroke: Some("#00876f".into()),
                    fill: None,
                    weight: Some(3.5),
                    pattern: Some(ExcalidrawStrokeStyle::Dotted),
                    rounded: None,
                    opacity: None,
                },
            ]);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let output = canvas.frame(Vec::new());
            let corner = canvas.area.center() + vec2(-55.25, 0.);
            let corner_dots = output
                .shapes
                .iter()
                .filter(|part| {
                    matches!(
                        &part.shape,
                        Shape::Circle(dot) if dot.center.distance(corner) < 1.
                            && (dot.radius - 2.).abs() < 0.01
                    )
                })
                .count();
            assert_eq!(corner_dots, 1, "a dot changed shape across the bend");
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_hairpin_draws_one_finite_translucent_segment() -> Result<()> {
    use eframe::egui::epaint::Primitive;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            for (name, points) in [
                ("out and back", vec![[0., 0.], [3., 0.], [0., 0.]]),
                ("partial return", vec![[0., 0.], [3., 0.], [0.5, 0.]]),
                (
                    "sampled return",
                    vec![[0., 0.], [1., 0.], [3., 0.], [0., 0.]],
                ),
                (
                    "rotated return",
                    vec![[0., 0.], [0.91, 0.31], [2.73, 0.93], [0., 0.]],
                ),
                (
                    "return after corner",
                    vec![[0., 1.9], [0., 0.], [3., 0.], [0., 0.]],
                ),
                (
                    "return across closing point",
                    vec![
                        [0., 0.],
                        [3., 0.],
                        [3., 0.8],
                        [2.9, 0.8],
                        [2.9, 0.],
                        [0., 0.],
                    ],
                ),
                (
                    "return before corner",
                    vec![[0., 0.], [3., 0.], [0., 0.], [0., 1.9]],
                ),
                (
                    "out and back through bend",
                    vec![[0., 0.], [2.5, 0.], [2.5, 1.4], [2.5, 0.], [0., 0.]],
                ),
                (
                    "back through two bends",
                    vec![
                        [0., 1.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                    ],
                ),
                (
                    "forward through two bends",
                    vec![
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [0., 1.],
                    ],
                ),
                (
                    "offset return through two bends",
                    vec![
                        [0., 1.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.505, 0.],
                        [0.005, 0.],
                    ],
                ),
                (
                    "middle branch",
                    vec![
                        [0., 0.5],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [-0.5, 0.],
                    ],
                ),
                (
                    "three passes after a turn",
                    vec![
                        [0., 1.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                    ],
                ),
                (
                    "partial return up the leading leg",
                    vec![
                        [0., 4.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [0., 2.],
                    ],
                ),
                (
                    "tip overshoot",
                    vec![
                        [0., 4.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 3.],
                    ],
                ),
                (
                    "stop and overshoot",
                    vec![
                        [0., 4.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [0., 2.],
                        [0., 5.],
                    ],
                ),
                (
                    "leading overshoot",
                    vec![
                        [0., 4.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [0., 5.],
                    ],
                ),
                (
                    "two legs",
                    vec![[0., 4.], [0., 0.], [2.5, 0.], [0., 0.], [0., 5.]],
                ),
                (
                    "return from first",
                    vec![
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 3.],
                    ],
                ),
                (
                    "back through vertex",
                    vec![
                        [0., 4.],
                        [0., 0.],
                        [2.5, 0.],
                        [2.5, 0.9],
                        [2.5, 0.],
                        [0., 0.],
                        [0., 2.],
                        [0., -2.],
                    ],
                ),
                (
                    "acute closed tip",
                    vec![
                        [0., 0.],
                        [30., 0.],
                        [8., 0.28],
                        [8., 25.],
                        [0., 25.],
                        [0., 0.],
                    ],
                ),
            ] {
                for pattern in [ExcalidrawStrokeStyle::Dashed, ExcalidrawStrokeStyle::Solid] {
                    let axis = vec2(points[1][0] as f32, points[1][1] as f32).normalized();
                    let temp = tempfile::tempdir()?;
                    let mut canvas =
                        Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
                    canvas.editor.actions(&[
                        CanvasAction::Path {
                            kind: CanvasElementKind::Freedraw,
                            points: points.clone(),
                            curved: false,
                            bind: false,
                        },
                        CanvasAction::Style {
                            stroke: Some("#000000".into()),
                            fill: None,
                            weight: Some(2.),
                            pattern: Some(pattern),
                            rounded: None,
                            opacity: Some(50u8.try_into()?),
                        },
                    ]);
                    canvas.frame(Vec::new());
                    canvas.drain().await?;
                    canvas.editor.zoom(8., None);
                    let mut output = canvas.frame(Vec::new());
                    // Exclude unrelated chrome and selection visuals outside the stroke.
                    output.shapes.retain(|clipped| match &clipped.shape {
                        Shape::LineSegment { stroke, .. } => stroke.width >= 15.,
                        Shape::Path(path) => path.stroke.width >= 15.,
                        _ => false,
                    });
                    // Interior samples avoid mesh diagonals and probe both legs and joins.
                    let origin = canvas.area.center();
                    let mut samples = vec![origin + axis * 14.25 + axis.rot90() * 2.5];
                    match name {
                        "return after corner" => {
                            samples = vec![origin + vec2(14.25, 2.5), origin + vec2(2.25, 3.5)];
                        }
                        "return across closing point" => samples[0] = origin + vec2(8.25, 2.5),
                        "return before corner" => samples.push(origin + vec2(2.25, 3.5)),
                        "out and back through bend" => samples[0] = origin + vec2(6.25, 2.5),
                        "back through two bends"
                        | "forward through two bends"
                        | "offset return through two bends"
                        | "three passes after a turn"
                        | "middle branch" => {
                            samples[0] = origin + vec2(10.25, 2.5);
                        }
                        "partial return up the leading leg" => {
                            samples[0] = origin + vec2(2.25, 12.5);
                        }
                        "tip overshoot"
                        | "return from first"
                        | "stop and overshoot"
                        | "leading overshoot"
                        | "two legs"
                        | "back through vertex" => {
                            // Each long example crosses a gap in the dashed pattern.
                            // Probe the continuous solid stroke along both the
                            // covered part and the extension beyond it.
                            if pattern == ExcalidrawStrokeStyle::Dashed {
                                samples = vec![origin + vec2(10.25, 2.5)];
                            } else if matches!(name, "tip overshoot" | "return from first") {
                                samples =
                                    vec![origin + vec2(18.25, 4.75), origin + vec2(18.25, 15.75)];
                            } else {
                                let tail = if name == "back through vertex" {
                                    -12.25
                                } else {
                                    35.25
                                };
                                samples = vec![
                                    origin + vec2(2.25, 12.5),
                                    origin + vec2(2.25, 24.75),
                                    origin + vec2(2.25, tail),
                                ];
                            }
                        }
                        // The dashed version starts with an open eight-unit
                        // run. Only the solid version has a closing miter.
                        "acute closed tip" if pattern == ExcalidrawStrokeStyle::Solid => {
                            samples.push(origin + vec2(-3.25, -4.5));
                        }
                        _ => {}
                    }
                    let meshes = canvas
                        .worker
                        .ctx
                        .tessellate(output.shapes, output.pixels_per_point);
                    for sample in samples {
                        let side = |p: Pos2, q: Pos2| (q - p).rot90().dot(sample - p);
                        let mut layers = 0;
                        for part in &meshes {
                            if let Primitive::Mesh(mesh) = &part.primitive {
                                assert!(
                                    mesh.vertices.iter().all(|v| {
                                        v.pos.is_finite() && v.pos.distance(origin) < 350.
                                    }),
                                    "{name} has nonfinite or outlying vertices at the turn"
                                );
                                for triangle in mesh.triangles() {
                                    let [a, b, c] = triangle.map(|i| mesh.vertices[i as usize]);
                                    let sides = [
                                        side(a.pos, b.pos),
                                        side(b.pos, c.pos),
                                        side(c.pos, a.pos),
                                    ];
                                    if [a, b, c].iter().all(|v| v.color.a().abs_diff(128) <= 1)
                                        && (sides.iter().all(|v| *v > 0.)
                                            || sides.iter().all(|v| *v < 0.))
                                    {
                                        layers += 1;
                                    }
                                }
                            }
                        }
                        assert_eq!(
                            layers,
                            1,
                            "{pattern:?} {name} must cover {:?} once",
                            sample - origin
                        );
                    }
                }
            }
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
                            && path.points[1].distance(origin + vec2(-48., 0.)) < 0.01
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

fn style_source() -> Result<Vec<CanvasAction>> {
    Ok(vec![
        CanvasAction::Shape {
            kind: CanvasElementKind::Rectangle,
            bounds: cloud_terrastodon_excalidraw::CanvasRect::between([-240., -80.], [-90., 60.]),
        },
        CanvasAction::Style {
            stroke: Some("#217e78".into()),
            fill: Some("#d0f3e9".into()),
            weight: Some(4.),
            pattern: Some(ExcalidrawStrokeStyle::Dotted),
            rounded: Some(true),
            opacity: Some(64u8.try_into()?),
        },
    ])
}

fn destination() -> CanvasAction {
    CanvasAction::Shape {
        kind: CanvasElementKind::Diamond,
        bounds: cloud_terrastodon_excalidraw::CanvasRect::between([42., -85.], [242., 85.]),
    }
}

fn clipboard_key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        modifiers,
        pressed,
        repeat: false,
    }
}

#[tokio::test]
async fn style_menu_reuses_paint_without_changing_the_target_geometry() -> Result<()> {
    use crate::canvas::CanvasShortcut;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.actions(&style_source()?);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            for name in ["Copy style", "Paste style"] {
                let command = canvas.menu_position(name);
                canvas.click(command);
                canvas.drain().await?;
                let shortcuts = CanvasShortcut::search(name);
                assert_eq!(shortcuts.len(), 1);
                assert_eq!(CanvasShortcut::search(&shortcuts[0].keys), shortcuts);
                if name == "Copy style" {
                    assert_eq!(canvas.editor.summary.revision.number, 1);
                    canvas.editor.act(destination());
                    canvas.frame(Vec::new());
                    canvas.drain().await?;
                }
            }
            let selected = canvas.editor.doc.selected().unwrap();
            assert_eq!(selected.kind, CanvasElementKind::Diamond);
            assert_eq!(selected.bounds.center(), [142., 0.]);
            assert_eq!(selected.stroke, "#217e78");
            assert_eq!(selected.opacity, 0.64);
            assert_eq!(canvas.editor.summary.revision.number, 3);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 2);
            assert_ne!(canvas.editor.doc.selected().unwrap().stroke, "#217e78");
            Ok(())
        })
        .await
}

#[tokio::test]
async fn releasing_alt_after_copy_style_keeps_the_next_ctrl_v_for_the_screenshot() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.editor.actions(&style_source()?);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let chord = Modifiers::COMMAND | Modifiers::ALT;
            canvas.clipboard_frame(
                vec![
                    Event::ModifiersChanged(chord),
                    Event::Copy,
                    clipboard_key(Key::C, chord, false),
                ],
                |_, _, _| panic!("copy triggered a paste"),
            );
            assert!(canvas.editor.copied_style_until.is_some());
            // Keep Ctrl down after copying. winit sends no V press
            // for the following image-only clipboard.
            canvas.clipboard_frame(
                vec![Event::ModifiersChanged(Modifiers::COMMAND)],
                |_, _, _| panic!("modifier release triggered a paste"),
            );
            let mut captures = 0;
            canvas.clipboard_frame(
                vec![clipboard_key(Key::V, Modifiers::COMMAND, false)],
                |editor, worker, at| {
                    captures += 1;
                    editor.paste_from(worker, at, || CanvasRaster::from_rgba(4, 4, vec![42; 64]));
                },
            );
            assert_eq!(captures, 1, "style copy swallowed Ctrl+V");
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().kind,
                CanvasElementKind::Image
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}

#[tokio::test]
async fn resolved_style_shortcuts_cross_documents_and_do_not_eat_the_next_screenshot() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let store = CanvasStore::new(temp.path().to_owned());
            let mut canvas = Drawing::new(&scope, store.clone())?;
            canvas.editor.actions(&style_source()?);
            canvas.frame(Vec::new());
            canvas.drain().await?;
            let chord = Modifiers::COMMAND | Modifiers::ALT;
            let clear = Event::ModifiersChanged(Modifiers::NONE);
            let release = clipboard_key(Key::V, Modifiers::NONE, false);
            let unexpected = |_: &mut CanvasEditor, _: &CanvasWorker, _: [f64; 2]| {
                panic!("unexpected image paste")
            };
            canvas.clipboard_frame(
                vec![Event::ModifiersChanged(chord), Event::Copy, clear.clone()],
                unexpected,
            );
            assert!(!canvas.editor.busy);
            assert!(canvas.editor.copied_style_until.is_some());
            canvas.editor =
                CanvasEditor::new(store.create("Second".parse()?, None, CanvasScene::blank()?)?);
            canvas.editor.act(destination());
            canvas.frame(Vec::new());
            canvas.drain().await?;
            canvas.frame(Vec::new());
            let id = canvas.editor.doc.selected().unwrap().id.clone();

            // The text could be a large clipboard scene. It must never
            // reach the ordinary paste path or create another element.
            canvas.clipboard_frame(
                vec![
                    Event::ModifiersChanged(chord),
                    Event::Paste("Unrelated clipboard".into()),
                    clear.clone(),
                ],
                unexpected,
            );
            canvas.clipboard_frame(vec![release.clone()], unexpected);
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 1);
            assert_eq!(canvas.editor.doc.selected().unwrap().stroke, "#217e78");
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(canvas.editor.summary.revision.number, 2);
            canvas.key(Key::Z, Modifiers::COMMAND);
            canvas.drain().await?;
            canvas.frame(Vec::new());
            assert_ne!(canvas.editor.doc.selected().unwrap().stroke, "#217e78");

            // Image-only clipboard: winit emits no key press or Paste.
            // Both modifiers can be released first, in a separate frame.
            canvas.clipboard_frame(vec![Event::ModifiersChanged(chord)], unexpected);
            canvas.clipboard_frame(
                vec![Event::ModifiersChanged(Modifiers::ALT), clear.clone()],
                unexpected,
            );
            canvas.clipboard_frame(vec![release.clone()], unexpected);
            assert_eq!(canvas.editor.doc.selected().unwrap().id, id);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().stroke_style,
                Some(ExcalidrawStrokeStyle::Dotted)
            );
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;

            // An abandoned style chord (e.g. AltGr) must not steal the
            // following image-only paste, even with no intervening click.
            canvas.clipboard_frame(vec![Event::ModifiersChanged(chord)], unexpected);
            canvas.clipboard_frame(vec![clear.clone()], unexpected);
            // A fresh Command+V still inserts the screenshot once.
            let mut captures = 0;
            canvas.clipboard_frame(
                vec![Event::ModifiersChanged(Modifiers::COMMAND), clear, release],
                |editor, worker, at| {
                    captures += 1;
                    editor.paste_from(worker, at, || CanvasRaster::from_rgba(4, 4, vec![42; 64]));
                },
            );
            assert_eq!(captures, 1);
            canvas.editor.finish(&canvas.worker);
            canvas.drain().await?;
            assert_eq!(canvas.editor.doc.drawing().elements.len(), 2);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().kind,
                CanvasElementKind::Image
            );
            canvas.worker.tracker.finish(&scope).await
        })
        .await
}
#[tokio::test]
async fn inline_text_font_and_style_visibility() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasTypeface;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::T, Modifiers::NONE);
            canvas.click(pos2(240., 250.));
            canvas.frame(vec![Event::Text("Inline".into())]);
            canvas.key(Key::Enter, Modifiers::NONE);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().text.as_deref(),
                Some("Inline")
            );
            let face = canvas.menu_position("Excalifont");
            canvas.click(face);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().typeface,
                CanvasTypeface::Excalifont
            );
            let sketch = canvas.menu_position("Sketch");
            canvas.click(sketch);
            canvas.drain().await?;
            assert_eq!(
                canvas.editor.doc.selected().unwrap().typeface,
                CanvasTypeface::Sketch
            );
            let mono = canvas.menu_position("Mono");
            canvas.click(mono);
            assert_eq!(
                canvas.editor.doc.selected().unwrap().typeface,
                CanvasTypeface::Mono
            );
            let style = canvas.menu_position("Style");
            canvas.click(style);
            assert!(canvas.editor.style_hidden);
            canvas.click(style);
            assert!(!canvas.editor.style_hidden);
            canvas.drain().await?;
            Ok(())
        })
        .await
}

#[tokio::test]
async fn drawing_style_carries_over_without_restylizing_existing_text() -> Result<()> {
    use cloud_terrastodon_excalidraw::CanvasRect;
    use cloud_terrastodon_excalidraw::CanvasTypeface;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            let shape = |x| CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([x, 0.], [x + 160., 90.]),
            };
            let label = |text: &str| CanvasAction::Label { text: text.into() };
            canvas.editor.act(shape(0.));
            canvas.editor.act(label("first"));
            canvas.editor.act(CanvasAction::SetFont {
                family: CanvasTypeface::Sketch,
            });
            canvas.editor.act(CanvasAction::Style {
                stroke: Some("#123456".into()),
                fill: Some("#ebcdef".into()),
                weight: Some(4.),
                opacity: Some(67u8.try_into()?),
                pattern: Some(ExcalidrawStrokeStyle::Dashed),
                rounded: Some(true),
            });
            canvas.editor.act(shape(240.));
            let item = canvas.editor.doc.selected().unwrap();
            assert_eq!(item.stroke, "#123456");
            assert_eq!(item.fill, "#ebcdef");
            assert_eq!(item.opacity, 0.67);
            assert!(item.rounded);
            assert_eq!(item.stroke_style, Some(ExcalidrawStrokeStyle::Dashed));
            let second = item.id.clone();
            canvas.editor.act(label("second"));
            assert_eq!(
                canvas
                    .editor
                    .doc
                    .drawing()
                    .label_for(&second)
                    .unwrap()
                    .typeface,
                CanvasTypeface::Sketch
            );
            canvas.editor.act(CanvasAction::Text {
                at: [0., 200.],
                text: "third".into(),
            });
            assert_eq!(
                canvas.editor.doc.selected().unwrap().typeface,
                CanvasTypeface::Sketch
            );
            canvas.editor.act(CanvasAction::SetFont {
                family: CanvasTypeface::Mono,
            });
            canvas.editor.act(CanvasAction::Text {
                at: [0., 250.],
                text: "fourth".into(),
            });
            assert_eq!(
                canvas.editor.doc.selected().unwrap().typeface,
                CanvasTypeface::Mono
            );
            canvas.editor.act(CanvasAction::Select {
                ids: vec![second.clone()],
            });
            canvas.editor.act(label("edited"));
            assert_eq!(
                canvas
                    .editor
                    .doc
                    .drawing()
                    .label_for(&second)
                    .unwrap()
                    .typeface,
                CanvasTypeface::Sketch
            );
            canvas.frame(vec![]);
            canvas.drain().await?;
            Ok(())
        })
        .await
}

#[tokio::test]
async fn inline_text_does_not_flash_a_soft_break_on_input() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let temp = tempfile::tempdir()?;
            let mut canvas = Drawing::new(&scope, CanvasStore::new(temp.path().to_owned()))?;
            canvas.key(Key::T, Modifiers::NONE);
            canvas.click(pos2(215., 270.));
            let words = "Keep these words together as they arrive";
            for frame in [
                canvas.frame(vec![Event::Text(words.into())]),
                canvas.frame(vec![]),
            ] {
                let text = frame
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        Shape::Text(t) if t.galley.text() == words => Some(t),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(text.galley.rows.len(), 1);
            }
            Ok(())
        })
        .await
}
