use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_composer::show_composer;
use super::agent_chat_entry::AgentChatEntry;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_thread::AgentChatThread;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use super::agent_chat_transcript::conversation_text;
use super::agent_chat_transcript_mode::AgentChatTranscriptMode;
use super::agent_chat_ui::show_agent_chat_header_bar;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentChatThreadTitleStore;
use cloud_terrastodon_shell::AgentPromptStore;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::RawInput;
use eframe::egui::TextEdit;
use teamy_cancellation::CancellationToken;
use teamy_tracing::DiagnosticReport;

fn thread() -> (WorkCache, AgentChatThread) {
    let model: OllamaModel = facet_json::from_str(
        r#"{"name":"test:latest","model":"test:latest","modified_at":"2026-01-01T00:00:00Z","size":1024,"digest":"test"}"#,
    )
    .unwrap();
    let cache = WorkCache::temporary().unwrap();
    let store = AgentChatThreadTitleStore::new(cache.root().join("chat-titles"));
    let thread = AgentChatThread::new_in_store(
        OllamaServerUrl::local().unwrap(),
        model,
        None,
        &store,
        &AgentPromptStore::new(cache.root().join("agent-chat")),
    )
    .unwrap();
    (cache, thread)
}

#[test]
fn refinement_starts_with_generated_help_and_its_own_draft() -> eyre::Result<()> {
    let (cache, mut source) = thread();
    source.draft = "Original draft".into();
    source
        .entries
        .push(AgentChatEntry::new("You", "Original message"));
    let prompt_store = AgentPromptStore::new(cache.root().join("agent-chat"));
    let updated_prompt = "Follow the new instructions.\nKeep multiline text.";
    prompt_store.save(updated_prompt)?;
    let invocation = "echo '```'";
    let refinement = CancellationToken::new().with_scope(|scope| {
        source.refinement_thread(
            AgentChatRuleRefinement {
                command: "echo".into(),
                invocation: invocation.into(),
            },
            &scope,
            &prompt_store,
        )
    })?;

    assert_eq!(refinement.model.name, source.model.name);
    assert_eq!(refinement.title, "Refine permissions · echo");
    assert!(refinement.entries.is_empty());
    assert!(!source.system_prompt_preview(None).contains(updated_prompt));
    assert!(
        refinement
            .system_prompt_preview(None)
            .starts_with(updated_prompt)
    );
    assert!(
        refinement
            .draft
            .contains(&format!("````\n{invocation}\n````"))
    );
    assert!(
        refinement
            .draft
            .contains(r#"agent rule test -- "echo '```'""#)
    );
    assert!(
        refinement
            .draft
            .contains("Generated output from `agent rule help list`")
    );
    assert!(refinement.draft.contains("--exact-arguments"));
    assert!(refinement.draft.contains("--action"));
    assert_eq!(source.draft, "Original draft");
    assert_eq!(source.entries[0].text, "Original message");
    Ok(())
}

#[test]
fn composer_preserves_shift_enter_and_sends_on_enter() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let frame = |thread: &mut AgentChatThread, events, focus| {
        let mut send = false;
        let mut output = context.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                if focus {
                    let id = ui.make_persistent_id("agent-chat-draft");
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
                send = CancellationToken::new()
                    .with_scope(|scope| {
                        eyre::Ok(show_composer(ui, thread, &scope, &mut None, &mut None))
                    })
                    .unwrap();
            },
        );
        output.textures_delta.clear();
        send
    };
    let enter = |modifiers| Event::Key {
        key: Key::Enter,
        physical_key: Some(Key::Enter),
        pressed: true,
        repeat: false,
        modifiers,
    };
    assert!(!frame(&mut thread, vec![], true));
    assert!(!frame(
        &mut thread,
        vec![Event::Text("first line".into()), enter(Modifiers::SHIFT)],
        false,
    ));
    assert!(frame(
        &mut thread,
        vec![Event::Text("second line".into()), enter(Modifiers::NONE)],
        false,
    ));
    assert_eq!(thread.draft, "first line\nsecond line");
}

#[test]
fn composer_focuses_when_clicking_padding_inside_scroll_area_and_accepts_typing() {
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::ScrollArea;
    use eframe::egui::Vec2;
    use eframe::egui::scroll_area::DragScroll;
    use eframe::egui::scroll_area::ScrollSource;

    let context = Context::default();
    let (_cache, mut thread) = thread();
    let mut frame = |events| {
        let mut composer_rect = Rect::NOTHING;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 160.0))),
                events,
                ..Default::default()
            },
            |ui| {
                composer_rect = ScrollArea::vertical()
                    .id_salt("agent-chat-composer-content")
                    .scroll_source(ScrollSource {
                        scroll_bar: true,
                        drag: DragScroll::Never,
                        mouse_wheel: true,
                    })
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let _ = CancellationToken::new()
                            .with_scope(|scope| {
                                eyre::Ok(show_composer(
                                    ui,
                                    &mut thread,
                                    &scope,
                                    &mut None,
                                    &mut None,
                                ))
                            })
                            .unwrap();
                    })
                    .inner_rect;
            },
        );
        output.textures_delta.clear();
        composer_rect
    };

    let rect = frame(vec![]);
    // Click inside the outer rounded composer's top-left inner padding (outside the text line itself).
    let padding_click = Pos2::new(rect.min.x + 4.0, rect.min.y + 4.0);
    frame(vec![
        Event::PointerMoved(padding_click),
        Event::PointerButton {
            pos: padding_click,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: padding_click,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    frame(vec![Event::Text("typed after padding click".into())]);
    assert_eq!(thread.draft, "typed after padding click");
}

#[test]
fn image_paste_is_routed_once_when_winit_forwards_only_the_key_release() {
    let context = Context::default();
    let mut draft = String::new();
    let mut frame = |events, request_focus| {
        let input = RawInput {
            events,
            ..Default::default()
        };
        AgentChatAttachment::note_paste_shortcut(&context, &input);
        let mut paste = false;
        let mut output = context.run_ui(input, |ui| {
            let edit = ui.add(TextEdit::singleline(&mut draft));
            if request_focus {
                edit.request_focus();
            }
            paste = AgentChatAttachment::take_paste_shortcut(ui, edit.id);
            assert!(!AgentChatAttachment::take_paste_shortcut(ui, edit.id));
        });
        output.textures_delta.clear();
        paste
    };
    let v = |pressed| Event::Key {
        key: Key::V,
        physical_key: Some(Key::V),
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    assert!(!frame(vec![], true));
    assert!(!frame(vec![v(true), Event::Text("v".into())], false));
    assert!(!frame(vec![v(false)], false));
    assert!(frame(vec![v(false)], false));
    assert_eq!(draft, "v");
}

#[test]
fn transcript_export_preserves_errors_and_strips_terminal_formatting() -> eyre::Result<()> {
    let (_cache, mut thread) = thread();
    thread.entries.push(AgentChatEntry::new(
        "Tool",
        "\x1b[31mCommand rejected\x1b[0m",
    ));
    thread.record_error(DiagnosticReport::new(eyre::eyre!(
        "prompt exceeds model context"
    )));
    thread.preview = "Partial **reply**".into();

    let export = CancellationToken::new().with_scope(|scope| {
        conversation_text(&thread, AgentChatTranscriptMode::Summaries, None, &scope)
    })?;
    assert!(export.starts_with("## Tool\n\nCommand rejected\n\n## Error\n\n"));
    assert!(export.contains("prompt exceeds model context"));
    assert!(export.ends_with("## Assistant\n\nPartial **reply**"));
    assert!(!export.contains('\x1b'));
    Ok(())
}

#[test]
fn transcript_export_includes_full_private_results_only_when_selected() -> eyre::Result<()> {
    let (_cache, mut thread) = thread();
    thread
        .entries
        .push(AgentChatEntry::tool_result(AgentChatToolResult {
            index: 3,
            status: AgentChatToolResultStatus::TooLarge {
                allowance_bytes: 2048,
            },
            model_text: Some(
                "The command succeeded. Tool result #3 was withheld because its JSON exceeds the current 2048-byte allowance."
                    .to_owned(),
            ),
            estimated_response_tokens: None,
            execution_duration: None,
            output: CliOutput::facet(["a".repeat(32 * 1024), "last row".to_owned()]),
        }));

    CancellationToken::new().with_scope(|scope| {
        let summary =
            conversation_text(&thread, AgentChatTranscriptMode::Summaries, None, &scope)?;
        assert!(summary.contains("Tool result #3 · Too large to share"));
        assert!(!summary.contains("last row"));

        let shapes = conversation_text(&thread, AgentChatTranscriptMode::Shapes, None, &scope)?;
        assert!(shapes.contains("\"name\": \"item\""));
        assert!(shapes.contains("\"type_name\": \"String\""));
        assert!(!shapes.contains("last row"));

        let full = conversation_text(&thread, AgentChatTranscriptMode::Results, None, &scope)?;
        let data = full
            .split_once("\n\n```json\n")
            .and_then(|(_, json)| json.strip_suffix("\n```"))
            .unwrap();
        let rows: Vec<String> = facet_json::from_str(data)?;
        assert_eq!(rows[0].len(), 32 * 1024);
        assert_eq!(rows[1], "last row");
        Ok(())
    })
}

#[test]
fn prompt_advertises_only_eligible_titles_and_tracks_cli_renames() -> eyre::Result<()> {
    let (cache, mut thread) = thread();
    let id = thread.id();
    let prompt = thread.system_prompt_preview(None);
    assert!(prompt.contains(&format!(
        r#"agent thread rename {id} "Short descriptive title""#
    )));
    assert!(!prompt.contains("{thread_id}"));

    let mut policy = AgentApprovalPolicy::default();
    policy.settings.read_only = true;
    let read_only = thread.system_prompt_preview(Some(&policy));
    assert!(read_only.contains(&id.to_string()));
    assert!(!read_only.contains("agent thread rename"));

    let cli = AgentChatThreadTitleStore::new(cache.root().join("chat-titles"));
    cli.rename(id, &"New from CLI".parse()?)?;
    thread.refresh_title()?;
    assert_eq!(thread.title, "New from CLI");
    assert!(
        !thread
            .system_prompt_preview(None)
            .contains("agent thread rename")
    );
    thread.rename("Manual title".into())?;
    assert!(cli.name_automatically(id, &"Too late".parse()?).is_err());
    assert_eq!(thread.title, "Manual title");
    Ok(())
}

#[test]
fn transcript_renders_centered_system_prompt_and_messenger_bubbles() -> eyre::Result<()> {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use super::agent_chat_transcript::show_system_prompt_bubble;
    use eframe::egui::Color32;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use eframe::egui::Visuals;

    let context = Context::default();
    context.set_visuals(Visuals::light());
    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());
    let system_prompt =
        "Line one of the system prompt.\nLine two of the system prompt.\nLine three hidden until expanded.";
    let mut entries = vec![
        AgentChatEntry::new("You", "Hello there"),
        AgentChatEntry::new("Assistant", "Hi! Checking your resources."),
        AgentChatEntry::tool_command("az rg list".to_owned()),
    ];

    let draw = |entries: &mut [AgentChatEntry], events| {
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.push_id("system-prompt", |ui| {
                    show_system_prompt_bubble(ui, system_prompt, &palette);
                });
                ui.add_space(12.0);
                let _ = CancellationToken::new().with_scope(|scope| {
                    for index in 0..entries.len() {
                        let (before, rest) = entries.split_at_mut(index);
                        let (entry, after) = rest.split_first_mut().unwrap();
                        ui.push_id(index, |ui| {
                            show_entry(ui, before, entry, after, &palette, &scope, &mut None);
                        });
                        ui.add_space(12.0);
                    }
                    eyre::Ok(())
                });
            },
        );
        output.textures_delta.clear();
        output
    };

    let find_bubble_rect = |frame: &eframe::egui::FullOutput, fill: Color32| {
        fn walk_shape(shape: &Shape, fill: Color32) -> Option<Rect> {
            match shape {
                Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
                Shape::Vec(children) => children.iter().find_map(|child| walk_shape(child, fill)),
                _ => None,
            }
        }
        frame
            .shapes
            .iter()
            .find_map(|clipped| walk_shape(&clipped.shape, fill))
    };
    let find_text = |frame: &eframe::egui::FullOutput, needle: &str| {
        fn walk_shape(shape: &Shape, needle: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(text) if text.galley.text().contains(needle) => {
                    Some(text.visual_bounding_rect().center())
                }
                Shape::Vec(children) => {
                    children.iter().find_map(|child| walk_shape(child, needle))
                }
                _ => None,
            }
        }
        frame
            .shapes
            .iter()
            .find_map(|clipped| walk_shape(&clipped.shape, needle))
    };

    let frame = draw(&mut entries, vec![]);
    let system_rect = find_bubble_rect(&frame, palette.system.fill)
        .expect("centered system prompt bubble should render");
    let user_rect =
        find_bubble_rect(&frame, palette.user.fill).expect("user bubble should render");
    let agent_rect =
        find_bubble_rect(&frame, palette.agent.fill).expect("agent bubble should render");
    let tool_rect =
        find_bubble_rect(&frame, palette.tool.fill).expect("tool bubble should render");

    let viewport_center = 450.0;
    // System prompt sits at the top and is horizontally centered.
    assert!(system_rect.bottom() < user_rect.top());
    assert!(
        (system_rect.center().x - viewport_center).abs() < 20.0,
        "system prompt should be centered: {system_rect:?}"
    );
    // User bubble aligns to the right; agent and tool bubbles align to the left.
    assert!(user_rect.center().x > viewport_center, "{user_rect:?}");
    assert!(agent_rect.center().x < viewport_center, "{agent_rect:?}");
    assert!(tool_rect.center().x < viewport_center, "{tool_rect:?}");
    assert!(user_rect.right() > agent_rect.right());
    assert!((agent_rect.left() - tool_rect.left()).abs() < 2.0);

    // System prompt begins collapsed and expands to show hidden lines when clicked.
    assert!(find_text(&frame, "Line three hidden until expanded.").is_none());
    let expand_pos = find_text(&frame, "Show full").expect("Show full button should be visible");
    let _ = draw(
        &mut entries,
        vec![
            Event::PointerMoved(expand_pos),
            Event::PointerButton {
                pos: expand_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let _ = draw(
        &mut entries,
        vec![
            Event::PointerMoved(expand_pos),
            Event::PointerButton {
                pos: expand_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let expanded = draw(&mut entries, vec![]);
    assert!(find_text(&expanded, "Line three hidden until expanded.").is_some());
    Ok(())
}

#[test]
fn failed_tool_command_and_tool_error_offer_one_click_combined_copy() -> eyre::Result<()> {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use eframe::egui::Color32;
    use eframe::egui::OutputCommand;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use eframe::egui::Visuals;

    let context = Context::default();
    context.set_visuals(Visuals::light());
    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());
    let command = "azure dev-ops project list --organization synthetic";
    let error = "Command failed\nExecuting shell stage 1\nsynthetic error";
    let mut entries = vec![
        AgentChatEntry::tool_command(command.to_owned()),
        AgentChatEntry::new("Tool", error),
    ];

    let draw = |entries: &mut [AgentChatEntry], events| {
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))),
                events,
                ..Default::default()
            },
            |ui| {
                let _ = CancellationToken::new().with_scope(|scope| {
                    for index in 0..entries.len() {
                        let (before, rest) = entries.split_at_mut(index);
                        let (entry, after) = rest.split_first_mut().unwrap();
                        ui.push_id(index, |ui| {
                            show_entry(ui, before, entry, after, &palette, &scope, &mut None);
                        });
                        ui.add_space(12.0);
                    }
                    eyre::Ok(())
                });
            },
        );
        output.textures_delta.clear();
        output
    };

    let find_text = |frame: &eframe::egui::FullOutput, needle: &str| {
        fn walk_shape(shape: &Shape, needle: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(text) if text.galley.text() == needle => {
                    Some(text.visual_bounding_rect().center())
                }
                Shape::Vec(children) => {
                    children.iter().find_map(|child| walk_shape(child, needle))
                }
                _ => None,
            }
        }
        frame
            .shapes
            .iter()
            .find_map(|clipped| walk_shape(&clipped.shape, needle))
    };

    let _ = draw(&mut entries, vec![]);
    let frame = draw(&mut entries, vec![]);
    let expected = format!("{command}\n\n{error}");

    for button_label in ["Copy with error", "Copy with command"] {
        let pos = find_text(&frame, button_label)
            .unwrap_or_else(|| panic!("expected {button_label:?} button"));
        let _ = draw(
            &mut entries,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        let release = draw(
            &mut entries,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        let copied = release
            .platform_output
            .commands
            .iter()
            .find_map(|cmd| match cmd {
                OutputCommand::CopyText(text) => Some(text.as_str()),
                _ => None,
            });
        assert_eq!(
            copied,
            Some(expected.as_str()),
            "{button_label} should copy command and error together"
        );
    }
    Ok(())
}

#[test]
fn message_selection_supports_shift_range_and_model_sent_export() -> eyre::Result<()> {
    let (_cache, mut thread) = thread();
    thread.entries.push(AgentChatEntry::new("You", "First question"));
    thread
        .entries
        .push(AgentChatEntry::assistant("First answer".to_owned()));
    thread
        .entries
        .push(AgentChatEntry::tool_command("echo hi".to_owned()));
    thread.entries.push(AgentChatEntry::new(
        "Tool",
        "Command failed\nLocal-only error summary",
    ));
    thread
        .entries
        .push(AgentChatEntry::tool_result(AgentChatToolResult {
            index: 0,
            status: AgentChatToolResultStatus::Withheld,
            model_text: Some(
                "The command succeeded. The user kept tool result #0 private.".to_owned(),
            ),
            estimated_response_tokens: Some(15),
            execution_duration: None,
            output: CliOutput::facet("secret-value".to_owned()),
        }));
    thread
        .entries
        .push(AgentChatEntry::assistant("Final reply".to_owned()));

    thread.set_selection_mode(true);
    thread.toggle_entry_selection(2, false);
    thread.toggle_entry_selection(5, true);
    assert_eq!(
        thread.selected_entries.iter().copied().collect::<Vec<_>>(),
        vec![2, 3, 4, 5]
    );

    CancellationToken::new().with_scope(|scope| {
        let selected_model_sent = conversation_text(
            &thread,
            AgentChatTranscriptMode::ModelSent,
            Some(&thread.selected_entries),
            &scope,
        )?;
        assert!(!selected_model_sent.contains("First question"));
        assert!(!selected_model_sent.contains("Local-only error summary"));
        assert!(!selected_model_sent.contains("secret-value"));
        assert!(selected_model_sent.contains("echo hi"));
        assert!(
            selected_model_sent
                .contains("The command succeeded. The user kept tool result #0 private.")
        );
        assert!(selected_model_sent.contains("Final reply"));
        eyre::Ok(())
    })?;

    thread.set_selection_mode(false);
    assert!(thread.selected_entries.is_empty());
    Ok(())
}

#[test]
fn raw_ollama_json_exports_valid_request_payload() -> eyre::Result<()> {
    use cloud_terrastodon_ollama_types::OllamaChatBody;
    use cloud_terrastodon_ollama_types::OllamaMessageRole;

    let (_cache, thread) = thread();
    let json = thread.raw_ollama_json(None, false)?;
    let body: OllamaChatBody = facet_json::from_str(&json)?;
    assert_eq!(body.model, thread.model.name);
    assert_eq!(body.messages.len(), 1);
    assert_eq!(body.messages[0].role, OllamaMessageRole::System);
    assert!(body.tools.is_empty());
    Ok(())
}

#[test]
fn assistant_and_tool_command_entries_display_token_counts() -> eyre::Result<()> {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use eframe::egui::Color32;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use eframe::egui::Visuals;

    let context = Context::default();
    context.set_visuals(Visuals::light());
    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());
    let mut entries = [
        AgentChatEntry::tool_command("az rg list --account personal --tenant personal".to_owned()),
        AgentChatEntry::assistant("Found two resource groups in your subscription.".to_owned()),
    ];
    let mut output = context.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))),
            ..Default::default()
        },
        |ui| {
            let _ = CancellationToken::new().with_scope(|scope| {
                for index in 0..entries.len() {
                    let (before, rest) = entries.split_at_mut(index);
                    let (entry, after) = rest.split_first_mut().unwrap();
                    ui.push_id(index, |ui| {
                        show_entry(ui, before, entry, after, &palette, &scope, &mut None);
                    });
                }
                eyre::Ok(())
            });
        },
    );
    output.textures_delta.clear();

    fn count_text(shape: &Shape, needle: &str) -> usize {
        match shape {
            Shape::Text(text) => usize::from(text.galley.text().contains(needle)),
            Shape::Vec(children) => children.iter().map(|child| count_text(child, needle)).sum(),
            _ => 0,
        }
    }
    let token_labels: usize = output
        .shapes
        .iter()
        .map(|clipped| count_text(&clipped.shape, "text tokens"))
        .sum();
    assert_eq!(
        token_labels, 2,
        "both Tool command and Assistant entries should show estimated text tokens"
    );
    Ok(())
}

#[test]
fn header_bar_places_thread_metadata_and_controls_in_the_agent_chat_row() -> eyre::Result<()> {
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    let context = Context::default();
    let (_cache, mut thread) = thread();
    thread.title = "Inspect resource groups".to_owned();
    let mut header_rect = Rect::NOTHING;
    let mut output = context.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 400.0))),
            ..Default::default()
        },
        |ui| {
            let start_y = ui.cursor().top();
            CancellationToken::new()
                .with_scope(|scope| {
                    show_agent_chat_header_bar(ui, Some(&mut thread), None, &scope);
                    eyre::Ok(())
                })
                .unwrap();
            let end_y = ui.cursor().top();
            header_rect = Rect::from_min_max(Pos2::new(0.0, start_y), Pos2::new(1100.0, end_y));
        },
    );
    output.textures_delta.clear();

    let find_text_rect = |needle: &str| {
        fn walk(shape: &Shape, needle: &str) -> Option<Rect> {
            match shape {
                Shape::Text(text) if text.galley.text().contains(needle) => {
                    Some(text.visual_bounding_rect())
                }
                Shape::Vec(children) => children.iter().find_map(|child| walk(child, needle)),
                _ => None,
            }
        }
        output
            .shapes
            .iter()
            .find_map(|clipped| walk(&clipped.shape, needle))
    };

    let heading = find_text_rect("Agent Chat").expect("Agent Chat heading");
    let title = find_text_rect("Inspect resource groups").expect("thread title");
    let model = find_text_rect("test:latest").expect("thread model status");
    let options = find_text_rect("Chat options").expect("Chat options button");
    let copy = find_text_rect("Copy conversation").expect("Copy conversation button");

    assert!(
        header_rect.height() <= 60.0,
        "combined header should stay a single compact row, got {header_rect:?}"
    );
    for rect in [heading, title, model, options, copy] {
        assert!(
            rect.top() >= header_rect.top() && rect.bottom() <= header_rect.bottom() + 2.0,
            "element {rect:?} should sit inside compact header {header_rect:?}"
        );
    }
    let metadata_mid_y = (title.top() + model.bottom()) * 0.5;
    assert!(
        (metadata_mid_y - heading.center().y).abs() <= 6.0,
        "title/status stack (mid_y={metadata_mid_y}) should align vertically with Agent Chat heading ({heading:?})"
    );
    assert!(heading.right() < title.left());
    assert!(title.right() < options.left());
    assert!(options.right() < copy.left());
    Ok(())
}

#[test]
fn composer_tracks_first_input_timestamp_and_clears_when_draft_empties() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let frame = |thread: &mut AgentChatThread, events, focus| {
        let mut output = context.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                if focus {
                    let id = ui.make_persistent_id("agent-chat-draft");
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
                let _ = CancellationToken::new()
                    .with_scope(|scope| {
                        eyre::Ok(show_composer(ui, thread, &scope, &mut None, &mut None))
                    })
                    .unwrap();
            },
        );
        output.textures_delta.clear();
    };

    assert!(thread.draft_started_at.is_none());
    frame(&mut thread, vec![], true);
    assert!(thread.draft_started_at.is_none());

    frame(&mut thread, vec![Event::Text("hello".into())], false);
    let started = thread
        .draft_started_at
        .expect("first typed input should record draft_started_at");

    frame(&mut thread, vec![Event::Text(" world".into())], false);
    assert_eq!(
        thread.draft_started_at,
        Some(started),
        "subsequent edits should keep the original first-input timestamp"
    );

    let backspace = Event::Key {
        key: Key::Backspace,
        physical_key: Some(Key::Backspace),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let select_all = Event::Key {
        key: Key::A,
        physical_key: Some(Key::A),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    frame(&mut thread, vec![select_all, backspace], false);
    assert!(thread.draft.is_empty());
    assert!(
        thread.draft_started_at.is_none(),
        "clearing the draft should reset draft_started_at"
    );
}

#[test]
fn user_assistant_and_tool_entries_display_tokens_per_second() -> eyre::Result<()> {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use eframe::egui::Color32;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use eframe::egui::Visuals;
    use std::time::Duration;

    let context = Context::default();
    context.set_visuals(Visuals::light());
    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());

    let mut user_entry = AgentChatEntry::new("You", "List my resource groups please.");
    user_entry.estimated_text_tokens = Some(8);
    user_entry.token_rate = AgentChatTokenRate::from_estimated(8, Duration::from_secs(4));

    let mut tool_error = AgentChatEntry::new("Tool", "Command rejected: unknown flag");
    tool_error.model_text = Some("Command rejected: unknown flag".to_owned());
    tool_error.estimated_text_tokens = Some(8);
    tool_error.token_rate = AgentChatTokenRate::from_estimated(8, Duration::from_millis(500));

    let mut entries = [
        user_entry,
        AgentChatEntry::tool_command_with_rate(
            "az rg list --account personal --tenant personal".to_owned(),
            AgentChatTokenRate::from_ollama_eval(45, Duration::from_secs(1)),
        ),
        tool_error,
        AgentChatEntry::tool_result(AgentChatToolResult {
            index: 0,
            output: CliOutput::facet("ok".to_owned()),
            status: AgentChatToolResultStatus::Shared,
            model_text: Some("\"ok\"".to_owned()),
            estimated_response_tokens: Some(12),
            execution_duration: Some(Duration::from_millis(250)),
        }),
        AgentChatEntry::assistant_with_rate(
            "Found two resource groups in your subscription.".to_owned(),
            AgentChatTokenRate::from_ollama_eval(192, Duration::from_secs(5)),
        ),
    ];

    let mut output = context.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 720.0))),
            ..Default::default()
        },
        |ui| {
            let _ = CancellationToken::new().with_scope(|scope| {
                for index in 0..entries.len() {
                    let (before, rest) = entries.split_at_mut(index);
                    let (entry, after) = rest.split_first_mut().unwrap();
                    ui.push_id(index, |ui| {
                        show_entry(ui, before, entry, after, &palette, &scope, &mut None);
                    });
                }
                eyre::Ok(())
            });
        },
    );
    output.textures_delta.clear();

    let mut texts = Vec::new();
    fn collect_text(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(text) => out.push(text.galley.text().to_owned()),
            Shape::Vec(children) => {
                for child in children {
                    collect_text(child, out);
                }
            }
            _ => {}
        }
    }
    for clipped in &output.shapes {
        collect_text(&clipped.shape, &mut texts);
    }

    for expected in [
        "2.0 tok/s",
        "45.0 tok/s",
        "16.0 tok/s",
        "48.0 tok/s",
        "38.4 tok/s",
    ] {
        assert!(
            texts.iter().any(|text| text.contains(expected)),
            "expected {expected:?} in transcript labels: {texts:?}"
        );
    }
    Ok(())
}
