use super::*;
use crate::notebook_variable_details::NotebookVariableDetails;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use eframe::egui::FullOutput;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Shape;

pub(super) fn draw(ctx: &Context, events: Vec<Event>, ui: impl FnMut(&mut Ui)) -> FullOutput {
    let mut output = ctx.run_ui(
        RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024.0, 760.0))),
            ..Default::default()
        },
        ui,
    );
    output.textures_delta.clear();
    output
}

fn labels(frame: &FullOutput) -> impl Iterator<Item = (&str, Pos2)> {
    frame.shapes.iter().filter_map(|shape| match &shape.shape {
        Shape::Text(text) => Some((text.galley.text(), text.visual_bounding_rect().center())),
        _ => None,
    })
}

pub(super) fn find(frame: &FullOutput, label: &str) -> Pos2 {
    labels(frame)
        .find(|(s, _)| *s == label)
        .unwrap_or_else(|| {
            panic!(
                "Missing {label:?} in {:?}",
                labels(frame).collect::<Vec<_>>()
            )
        })
        .1
}

pub(super) fn button(pos: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[tokio::test]
async fn notebook_replayed_error_keeps_styles_and_plain_inspectable_text() -> Result<()> {
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_shell::NotebookCellOutputSnapshot;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            );
            let mut cell = NotebookCell::new(
                1,
                false,
                "run-as agent { az rg list }".into(),
                NotebookCellTrust::Trusted,
            );
            // Use explicit SGR so the diagnostic has color even without a terminal
            // or global color-eyre hook in this test process.
            let diagnostic = DiagnosticReport::new(eyre!(
                "Denied\n\x1b[91mLocation:\x1b[0m example.rs:12\n\x1b[38;5;81mSPANTRACE\x1b[0m"
            ));
            let styled = diagnostic.styled().to_string();
            let plain = diagnostic.to_string();
            assert_ne!(styled, plain);
            cell.error = Some(diagnostic);
            let notebook = NotebookId::new();
            let mut vars = ShellVariables::default();
            cell.sync_result(notebook, &vars);
            let command = NotebookCellOutputShowArgs {
                notebook: Some(notebook),
                cell: cell.cell_uuid,
                pid: None,
            }
            .command();
            let local = command
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&executor, Some(&vars), false)
                .await?
                .invoke_with_variables_mut(&executor, &mut vars)
                .await?;
            let stored = vars
                .notebook_outputs
                .get(notebook, cell.cell_uuid, None, None)
                .unwrap();
            let snapshot = NotebookCellOutputSnapshot::capture(cell.cell_uuid, &stored, &scope)?;
            let remote = facet_json::from_str::<NotebookCellOutputSnapshot>(
                &facet_json::to_string(&snapshot)?,
            )?
            .into_output();
            for output in [local, remote] {
                assert_eq!(
                    output
                        .render(Some(OutputFormat::Text), false, &scope)?
                        .unwrap(),
                    plain
                );
                let json = output
                    .render(Some(OutputFormat::Json), false, &scope)?
                    .unwrap();
                assert!(json.contains("SPANTRACE") && !json.contains("001b"));
                assert_eq!(
                    output
                        .render_styled_preview(OutputFormat::Text, &scope)?
                        .unwrap(),
                    styled
                );
                let cell = NotebookCellOutput::new(output, &scope)?;
                let frame = draw(&Context::default(), Vec::new(), |ui| {
                    cell.show(ui, Id::new("replay"), false, &scope, |_, _| {});
                });
                let text = frame
                    .shapes
                    .iter()
                    .find_map(|clip| match &clip.shape {
                        Shape::Text(text) if text.galley.text().contains("SPANTRACE") => Some(text),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(text.galley.text(), plain);
                let mut colors = text
                    .galley
                    .job
                    .sections
                    .iter()
                    .map(|s| s.format.color)
                    .collect::<Vec<_>>();
                colors.sort_by_key(|c| c.to_array());
                colors.dedup();
                assert!(colors.len() >= 3);
            }
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn ctrl_enter_keeps_the_editor_focused_through_two_manual_runs() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let tracker = AppWorkTracker::new();
            let mut cell = NotebookCell::new(
                1,
                false,
                "[1,2,3] | count".into(),
                NotebookCellTrust::Trusted,
            );
            cell.trace_enabled = true;
            let profile = super::test_read_profile()?;
            let log = OperationAuthorizationDecisionLog::in_memory();
            let ctx = Context::default();
            let mut variables = ShellVariables::default();
            let notebook = NotebookId::new().to_string();
            let render = |cell: &mut NotebookCell, vars: &mut ShellVariables, events, focus| {
                draw(&ctx, events, |ui| {
                    ui.add_space(32.0);
                    cell.show(
                        ui,
                        vars,
                        &executor,
                        &GuiWorkCache::CallerOwned,
                        &tracker,
                        &notebook,
                        &profile,
                        &log,
                        focus,
                        false,
                        0,
                        false,
                        false,
                        false,
                        |_, _| {},
                    );
                    assert!(ui.memory(|m| m.has_focus(ui.make_persistent_id("shell-cell-editor"))));
                })
            };
            render(&mut cell, &mut variables, Vec::new(), true);
            for run in 1..=2 {
                let keys = [true, false].map(|pressed| Event::Key {
                    key: Key::Enter,
                    physical_key: Some(Key::Enter),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::CTRL | Modifiers::COMMAND,
                });
                render(&mut cell, &mut variables, keys.to_vec(), false);
                tokio::time::timeout(Duration::from_secs(10), async {
                    while cell.checking.is_some() {
                        tokio::task::yield_now().await;
                        render(&mut cell, &mut variables, Vec::new(), false);
                    }
                    assert!(
                        cell.pending.is_some(),
                        "{:?}",
                        cell.error.as_ref().map(ToString::to_string)
                    );
                    render(
                        &mut cell,
                        &mut variables,
                        vec![Event::Text("ignored".into())],
                        false,
                    );
                    while cell.pending.is_some() {
                        cell.poll_run(&mut variables);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                assert_eq!(cell.output_revision, run);
                assert_eq!(cell.source, "[1,2,3] | count");
                assert!(
                    cell.error.is_none(),
                    "{:?}",
                    cell.error.as_ref().map(ToString::to_string)
                );
                let frame = render(&mut cell, &mut variables, Vec::new(), false);
                find(&frame, "Pipeline trace");
                find(&frame, "Input");
                find(&frame, "Final result");
                let status = draw(&Context::default(), Vec::new(), |ui| cell.show_status(ui));
                assert!(
                    labels(&status).next().is_none(),
                    "an idle traced cell retained its timer"
                );
            }
            eyre::Ok(())
        })
        .await
}

#[test]
fn notebook_cell_id_moves_below_empty_logs_when_the_pane_is_narrow() {
    use cloud_terrastodon_shell::NotebookCellOutputShowArgs;
    let command = NotebookCellOutputShowArgs {
        pid: None,
        notebook: Some(NotebookId::new()),
        cell: NotebookCellId::new(),
    };
    let frame = draw(&Context::default(), Vec::new(), |ui| {
        ui.set_width(316.0);
        NotebookCellLogs::show(None, ui, command.clone());
    });
    let id = find(&frame, &command.cell.to_string());
    let message = find(&frame, "No logs emitted for this cell");
    assert!(id.x > message.x && id.y > message.y + 10.0);
}

#[test]
fn split_notebook_keeps_profile_and_cell_address_inside_the_pane() -> Result<()> {
    use crate::rule_profile_picker::show_rule_profile_picker;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use cloud_terrastodon_shell::CommandProfileId;
    use eframe::egui::ScrollArea;
    use eframe::egui::UiBuilder;

    let directory = tempfile::tempdir()?;
    let policy = AgentApprovalStore::new(directory.path().into())
        .create_profile(CommandProfileId::new("offline")?, None)?;
    CancellationToken::new().with_scope(|scope| {
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope,
        );
        let profile = super::test_read_profile()?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let tracker = AppWorkTracker::new();
        let mut variables = ShellVariables::default();
        let mut cell = NotebookCell::new(1, false, "echo hi".into(), NotebookCellTrust::Trusted);
        let notebook = NotebookId::new().to_string();
        let id = cell.cell_uuid.to_string();
        let ctx = Context::default();
        let mut selected = CommandProfileId::default();
        let mut failures = Vec::new();
        for (width, markdown) in [
            870., 620., 584., 544., 500., 475., 450., 420., 390., 355., 312., 270., 225.,
        ]
        .into_iter()
        .map(|width| (width, false))
        .chain([(620., true)])
        {
            cell.markdown = markdown;
            let bounds = Rect::from_min_size(Pos2::new(98., 35.), vec2(width, 620.));
            let frame = draw(&ctx, vec![], |ui| {
                let mut pane = ui.new_child(UiBuilder::new().max_rect(bounds));
                pane.shrink_clip_rect(bounds);
                pane.horizontal_wrapped(|ui| {
                    let _ = ui.button("Run all");
                    ui.separator();
                    for title in ["+ Code", "+ Markdown", "Copy notebook", "Import notebook"] {
                        let _ = ui.button(title);
                    }
                    ui.separator();
                    show_rule_profile_picker(ui, &policy, &mut selected);
                });
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut pane, |ui| {
                        cell.show(
                            ui,
                            &mut variables,
                            &executor,
                            &GuiWorkCache::CallerOwned,
                            &tracker,
                            &notebook,
                            &profile,
                            &log,
                            false,
                            false,
                            0,
                            false,
                            false,
                            false,
                            |_, _| {},
                        );
                    });
            });
            if cell.markdown {
                assert!(!labels(&frame).any(|(s, _)| s == "No logs emitted for this cell"));
                continue;
            }
            for label in ["Follow default · default", id.as_str()] {
                let text = frame
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text() == label => {
                            Some(text.visual_bounding_rect())
                        }
                        _ => None,
                    });
                if text.is_none_or(|rect| {
                    rect.left() < bounds.left() - 1.0 || rect.right() > bounds.right() + 1.0
                }) {
                    failures.push((width, label, text));
                }
            }
        }
        assert!(failures.is_empty(), "off-pane controls {failures:?}");
        eyre::Ok(())
    })
}

#[test]
fn notebook_gutter_selects_and_drags_separately_from_the_hover_toolbar() -> Result<()> {
    CancellationToken::new().with_scope(|scope| {
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope,
        );
        let tracker = AppWorkTracker::new();
        let mut cell = NotebookCell::new(2, false, "echo hi".into(), NotebookCellTrust::Trusted);
        let profile = super::test_read_profile()?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let ctx = Context::default();
        let mut variables = ShellVariables::default();
        let notebook = NotebookId::new().to_string();
        let mut render = |events, selected| {
            let mut action = None;
            let frame = draw(&ctx, events, |ui| {
                ui.add_space(32.0);
                action = cell.show(
                    ui,
                    &mut variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    &notebook,
                    &profile,
                    &log,
                    false,
                    selected,
                    1,
                    false,
                    false,
                    false,
                    |_, _| {},
                );
            });
            (frame, action)
        };
        let (initial, _) = render(Vec::new(), false);
        let code = find(&initial, "echo hi");
        let play = find(&initial, "▶");
        let number = find(&initial, "[2]");
        assert!(play.x < code.x && number.y > play.y);
        assert!(!labels(&initial).any(|(s, _)| s == "▶↑"));
        let (hovered, _) = render(vec![Event::PointerMoved(code)], false);
        assert_eq!(find(&hovered, "echo hi"), code);
        let above = find(&hovered, "▶↑");
        let below = find(&hovered, "▶↓");
        assert!(above.y < code.y && below.x > above.x);
        render(button(above, true), false);
        assert!(matches!(
            render(button(above, false), false).1,
            Some(NotebookCellAction::RunAbove)
        ));
        render(button(below, true), false);
        assert!(matches!(
            render(button(below, false), false).1,
            Some(NotebookCellAction::RunFromHere)
        ));
        render(button(number, true), false);
        assert!(matches!(
            render(button(number, false), false).1,
            Some(NotebookCellAction::Select(_, _))
        ));
        let grip = play - vec2(24.0, 0.0);
        render(button(grip, true), true);
        let (_, action) = render(vec![Event::PointerMoved(grip + vec2(0.0, 35.0))], true);
        assert!(matches!(action, Some(NotebookCellAction::BeginDrag(_))));
        render(button(grip + vec2(0.0, 35.0), false), true);
        let more = find(&render(vec![Event::PointerMoved(code)], true).0, "…");
        render(button(more, true), true);
        render(button(more, false), true);
        let trace = find(&render(Vec::new(), true).0, "Trace pipeline");
        render(button(trace, true), true);
        render(button(trace, false), true);
        render(vec![Event::PointerMoved(code)], true);
        render(button(more, true), true);
        render(button(more, false), true);
        let popup = render(Vec::new(), true).0;
        let toggle = find(&popup, "Move cell toolbar to the left");
        render(button(toggle, true), true);
        render(button(toggle, false), true);
        let shifted = render(vec![Event::PointerMoved(code)], true).0;
        let new_more = find(&shifted, "…");
        assert!(new_more.x < more.x);
        assert_eq!(find(&shifted, "echo hi"), code);
        let delete = new_more + vec2(31.0, 0.0);
        render(button(delete, true), true);
        assert!(matches!(
            render(button(delete, false), true).1,
            Some(NotebookCellAction::Remove)
        ));
        assert!(cell.trace_enabled);
        assert!(cell.pending.is_none());
        Ok(())
    })
}

#[test]
fn delete_button_stays_enabled_during_batch_run_for_non_active_cells_only() -> Result<()> {
    CancellationToken::new().with_scope(|scope| {
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope,
        );
        let tracker = AppWorkTracker::new();
        let profile = super::test_read_profile()?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let ctx = Context::default();
        let mut variables = ShellVariables::default();
        let notebook = NotebookId::new().to_string();

        let click_delete = |cell: &mut NotebookCell,
                            vars: &mut ShellVariables,
                            batch_running: bool,
                            cell_active_in_run: bool| {
            let mut render = |events| {
                let mut action = None;
                let frame = draw(&ctx, events, |ui| {
                    ui.add_space(32.0);
                    action = cell.show(
                        ui,
                        vars,
                        &executor,
                        &GuiWorkCache::CallerOwned,
                        &tracker,
                        &notebook,
                        &profile,
                        &log,
                        true,
                        false,
                        0,
                        batch_running,
                        cell_active_in_run,
                        false,
                        |_, _| {},
                    );
                });
                (frame, action)
            };
            let (frame, _) = render(Vec::new());
            let more = find(&frame, "…");
            let delete = more + vec2(31.0, 0.0);
            render(button(delete, true));
            render(button(delete, false)).1
        };

        // Queued / idle cell while a batch run is active: Delete MUST be enabled.
        let mut queued = NotebookCell::new(
            1,
            false,
            "variable set --help".into(),
            NotebookCellTrust::Trusted,
        );
        assert!(matches!(
            click_delete(&mut queued, &mut variables, true, false),
            Some(NotebookCellAction::Remove)
        ));

        // Actively running cell in the batch: Delete MUST be disabled.
        let mut active = NotebookCell::new(
            2,
            false,
            "$heard = transcriber listen | background".into(),
            NotebookCellTrust::Trusted,
        );
        let _cancel = active.begin_test_run();
        assert!(click_delete(&mut active, &mut variables, true, true).is_none());

        // Cell marked active in run (even before task spawns): Delete MUST be disabled.
        let mut scheduled_active =
            NotebookCell::new(3, false, "pause".into(), NotebookCellTrust::Trusted);
        assert!(click_delete(&mut scheduled_active, &mut variables, true, true).is_none());

        Ok(())
    })
}

#[test]
fn notebook_variable_table_opens_the_value_and_shape_with_independent_tabs() -> Result<()> {
    CancellationToken::new().with_scope(|scope| {
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.0);
        let mut variables = ShellVariables::default();
        variables.set("example", CliOutput::facet("first".to_owned()))?;
        variables.set("items", CliOutput::facet(vec![1, 2, 3]))?;
        let render = |variables: &mut ShellVariables, events| {
            draw(&ctx, events, |ui| {
                NotebookVariableDetails::show_variables(
                    ui,
                    variables,
                    false,
                    &scope,
                    |_, _| {},
                    |_, _| {},
                );
            })
        };
        let click = |variables: &mut ShellVariables, frame: &FullOutput, name| {
            let pos = find(frame, name);
            render(variables, button(pos, true));
            render(variables, button(pos, false));
            render(variables, Vec::new())
        };
        let initial = render(&mut variables, Vec::new());
        let name = find(&initial, "example");
        let data_type = find(&initial, "String");
        assert!(data_type.x > name.x && (name.y - data_type.y).abs() < 2.0);
        find(&initial, "first");
        let expanded = click(&mut variables, &initial, "▸");
        let settled = render(&mut variables, Vec::new());
        let items = find(&settled, "items");
        assert!(items.y > find(&settled, "Value").y && items.y < name.y + 240.0);
        let json = click(&mut variables, &expanded, "JSON");
        find(&json, "Copy JSON");
        let shape = click(&mut variables, &json, "Shape");
        assert!(!labels(&shape).any(|(s, _)| s == "Copy JSON"));
        let pretty = click(&mut variables, &shape, "Facet Pretty");
        find(&pretty, "Copy Facet Pretty");
        let value = click(&mut variables, &pretty, "Value");
        find(&value, "Copy JSON");
        variables.set("example", CliOutput::facet("other".to_owned()))?;
        let updated = render(&mut variables, Vec::new());
        find(&updated, "other");
        find(&updated, "Copy JSON");
        assert!(labels(&updated).any(|(s, _)| s.contains("\"other\"")));
        assert!(!labels(&updated).any(|(s, _)| s.contains("first")));
        click(&mut variables, &updated, "Remove");
        assert!(variables.get("example").is_none());
        Ok(())
    })
}

#[tokio::test]
async fn notebook_pipeline_trace_switches_between_materialized_stage_results() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            );
            let plan = "[1,2,3] | where { $_ > 1 } | count"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook(&executor)
                .await?;
            let (value, trace) = ShellPipelineTrace::capture(
                plan.invoke_with_variables(&executor, &ShellVariables::default()),
            )
            .await;
            value?;
            let ctx = Context::default();
            let render = |events| {
                draw(&ctx, events, |ui| {
                    notebook_pipeline_trace::show(ui, &trace, false, &scope, |_, _| {});
                })
            };
            let frame = render(Vec::new());
            assert!(find(&frame, "Input").x < find(&frame, "Output").x);
            let filter = find(&frame, &format!("2  {}", trace.steps[1].command));
            render(button(filter, true));
            let filtered = render(button(filter, false));
            let toggle = find(&filtered, "Row links");
            assert!(find(&filtered, "Input").x < find(&filtered, "Output").x);
            assert!(!labels(&filtered).any(|(label, _)| label == "JSON"));
            render(button(toggle, true));
            let full = render(button(toggle, false));
            assert_eq!(
                labels(&full).filter(|(label, _)| *label == "JSON").count(),
                2
            );
            let first = find(&frame, &format!("1  {}", trace.steps[0].command));
            render(button(first, true));
            let first_only = render(button(first, false));
            find(&first_only, "Output");
            assert!(!labels(&first_only).any(|(s, _)| s == "Input"));
            Ok(())
        })
        .await
}
