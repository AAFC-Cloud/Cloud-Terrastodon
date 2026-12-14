use super::agent_chat_attachment::AgentChatAttachment;
use super::agent_chat_composer::show_composer;
use super::agent_chat_composer::show_composer_panel;
use super::agent_chat_entry::AgentChatEntry;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_thread::AgentChatThread;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_logs::AgentChatToolLogs;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use super::agent_chat_transcript::conversation_text;
use super::agent_chat_transcript_mode::AgentChatTranscriptMode;
use super::agent_chat_ui::show_agent_chat_header_bar;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_ollama_types::OllamaImage;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentChatSettings;
use cloud_terrastodon_shell::AgentChatThreadTitleStore;
use cloud_terrastodon_shell::AgentModelDefaults;
use cloud_terrastodon_shell::AgentPromptStore;
use eframe::egui::Color32;
use eframe::egui::ColorImage;
use eframe::egui::Context;
use eframe::egui::CornerRadius;
use eframe::egui::Event;
use eframe::egui::FullOutput;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::MouseWheelUnit;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextureOptions;
use eframe::egui::TouchPhase;
use eframe::egui::Vec2;
use eframe::egui::ViewportId;
use eframe::egui::ViewportInfo;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogBuffer;
use teamy_tracing::capture::LogLevel;
use teamy_tracing::capture::LogRecord;
use teamy_tracing::capture::LogSpan;
use teamy_tracing::capture::LogValue;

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
fn thread_limits_inherit_model_defaults_until_overridden() -> eyre::Result<()> {
    let (_cache, mut thread) = thread();
    let model = thread.model.name.as_str().to_owned();
    let mut policy = AgentApprovalPolicy::default();
    assert_eq!(thread.inherited_context_tokens(Some(&policy)), None);
    assert_eq!(thread.effective_context_tokens(Some(&policy)), None);
    thread.model_maximum = Some(262_144);
    assert_eq!(
        thread.effective_context_tokens(Some(&policy)),
        Some(262_144)
    );
    assert_eq!(
        thread.inherited_max_result_tokens(Some(&policy)),
        (
            AgentChatSettings::default().max_result_tokens,
            "global default"
        )
    );

    policy.set_model_defaults(
        &model,
        AgentModelDefaults {
            context_tokens: Some(8_192),
            max_result_tokens: Some(512),
        },
    );
    assert_eq!(thread.inherited_context_tokens(Some(&policy)), Some(8_192));
    assert_eq!(thread.effective_context_tokens(Some(&policy)), Some(8_192));
    assert_eq!(
        thread.context_usage(Some(&policy)).requested_context_tokens,
        Some(8_192)
    );
    assert_eq!(
        thread.inherited_max_result_tokens(Some(&policy)),
        (512, "model default")
    );
    assert_eq!(thread.effective_max_result_tokens(Some(&policy)), 512);

    thread.context_tokens_override = Some(32_768);
    thread.max_result_tokens_override = Some(2_048);
    policy.set_model_defaults(
        &model,
        AgentModelDefaults {
            context_tokens: Some(16_384),
            max_result_tokens: Some(1_024),
        },
    );
    assert_eq!(thread.inherited_context_tokens(Some(&policy)), Some(16_384));
    assert_eq!(thread.effective_context_tokens(Some(&policy)), Some(32_768));
    assert_eq!(
        thread.inherited_max_result_tokens(Some(&policy)),
        (1_024, "model default")
    );
    assert_eq!(thread.effective_max_result_tokens(Some(&policy)), 2_048);
    Ok(())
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
fn composer_padding_click_focuses_across_press_and_release_frames_and_accepts_typing() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let (rect, draft_id, _) = run_composer_frame(&context, &mut thread, vec![], true);
    // Click inside the outer rounded composer's top-left padding (outside the text line itself).
    let padding_click = Pos2::new(rect.min.x + 4.0, rect.min.y + 4.0);

    let (_, _, press_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_move(padding_click), pointer_press(padding_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    assert!(press_output.platform_output.ime.is_some());
    assert!(repaint_delay(&press_output) < Duration::MAX);

    let (_, _, release_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_release(padding_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    assert!(release_output.platform_output.ime.is_some());

    run_composer_frame(
        &context,
        &mut thread,
        vec![Event::Text("typed after padding click".into())],
        true,
    );
    assert_eq!(thread.draft, "typed after padding click");

    // Clicking the padding again while already focused must not surrender focus.
    let (_, _, press_again_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_press(padding_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    assert!(press_again_output.platform_output.ime.is_some());

    let (_, _, release_again_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_release(padding_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    assert!(release_again_output.platform_output.ime.is_some());
}

#[test]
fn composer_attachment_gap_click_retains_focus_and_accepts_typing() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let thumbnail = context.load_texture(
        "test-attachment-thumbnail",
        ColorImage::filled([1, 1], Color32::WHITE),
        TextureOptions::NEAREST,
    );
    thread.attachments.push(AgentChatAttachment {
        image: OllamaImage::from_bytes(b"test").unwrap(),
        thumbnail,
    });
    let (rect, draft_id, _) = run_composer_frame(&context, &mut thread, vec![], true);
    // Empty space beside the thumbnail: inside the composer input area, outside the text edit.
    let gap_click = Pos2::new(rect.max.x - 30.0, rect.min.y + 12.0);

    let (_, _, press_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_move(gap_click), pointer_press(gap_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    assert!(repaint_delay(&press_output) < Duration::MAX);

    let (_, _, release_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_release(gap_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    assert!(repaint_delay(&release_output) < Duration::MAX);

    let (_, _, settled_output) = run_composer_frame(&context, &mut thread, vec![], true);
    assert!(settled_output.platform_output.ime.is_some());

    run_composer_frame(
        &context,
        &mut thread,
        vec![Event::Text("typed beside image".into())],
        true,
    );
    assert_eq!(thread.draft, "typed beside image");
}

#[test]
fn composer_border_tracks_focus_and_os_window_focus() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let style = context.global_style();
    let focused_color = style.visuals.selection.stroke.color;
    let unfocused_color = style.visuals.widgets.noninteractive.bg_stroke.color;
    let (rect, draft_id, _) = run_composer_frame(&context, &mut thread, vec![], true);
    let padding_click = Pos2::new(rect.min.x + 4.0, rect.min.y + 4.0);

    run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_move(padding_click), pointer_press(padding_click)],
        true,
    );
    let (_, _, focused_output) = run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_release(padding_click)],
        true,
    );
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    let stroke = composer_border_stroke(&focused_output, rect).expect("composer border");
    assert_eq!(stroke.color, focused_color);

    // The OS window lost focus while egui memory still holds the draft focus.
    let (_, _, unfocused_output) = run_composer_frame(&context, &mut thread, vec![], false);
    assert!(context.memory(|memory| memory.has_focus(draft_id)));
    let stroke = composer_border_stroke(&unfocused_output, rect).expect("composer border");
    assert_eq!(stroke.color, unfocused_color);

    // Regain OS focus, then click outside the composer: the border must not stay blue.
    let (rect, _, _) = run_composer_frame(&context, &mut thread, vec![], true);
    let outside = Pos2::new((rect.max.x + 6.0).min(595.0), (rect.max.y + 6.0).min(155.0));
    run_composer_frame(
        &context,
        &mut thread,
        vec![pointer_move(outside), pointer_press(outside)],
        true,
    );
    let (_, _, outside_release_output) =
        run_composer_frame(&context, &mut thread, vec![pointer_release(outside)], true);
    assert!(!context.memory(|memory| memory.has_focus(draft_id)));
    let stroke = composer_border_stroke(&outside_release_output, rect).expect("composer border");
    assert_eq!(stroke.color, unfocused_color);
}

fn run_composer_frame(
    context: &Context,
    thread: &mut AgentChatThread,
    events: Vec<Event>,
    focused: bool,
) -> (Rect, Id, FullOutput) {
    let mut composer_rect = Rect::NOTHING;
    let mut draft_id = None;
    let mut output = context.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 160.0))),
            focused,
            events,
            ..Default::default()
        },
        |ui| {
            composer_rect = ui
                .scope(|ui| {
                    draft_id = Some(ui.make_persistent_id("agent-chat-draft"));
                    let _ = CancellationToken::new()
                        .with_scope(|scope| {
                            eyre::Ok(show_composer(ui, thread, &scope, &mut None, &mut None))
                        })
                        .unwrap();
                })
                .response
                .rect;
        },
    );
    output.textures_delta.clear();
    (composer_rect, draft_id.unwrap(), output)
}

fn pointer_move(pos: Pos2) -> Event {
    Event::PointerMoved(pos)
}

fn pointer_press(pos: Pos2) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }
}

fn pointer_release(pos: Pos2) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }
}

fn repaint_delay(output: &FullOutput) -> Duration {
    output
        .viewport_output
        .get(&ViewportId::ROOT)
        .map_or(Duration::MAX, |viewport| viewport.repaint_delay)
}

fn composer_border_stroke(output: &FullOutput, composer_rect: Rect) -> Option<Stroke> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Rect(rect) if rect.rect == composer_rect && rect.stroke.width > 0.0 => {
                Some(rect.stroke)
            }
            _ => None,
        })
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
                allowance_tokens: 512,
                actual_tokens: 1024,
                actual_tokens_capped: false,
                runner_headroom_tokens: 4096,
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
        let summary = conversation_text(&thread, AgentChatTranscriptMode::Summaries, None, &scope)?;
        assert!(summary.contains("Tool result #3 · Withheld from model"));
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
fn prompt_omits_title_task_and_tracks_cli_renames() -> eyre::Result<()> {
    let (cache, mut thread) = thread();
    let id = thread.id();
    let prompt = thread.system_prompt_preview(None);
    assert!(!prompt.contains("agent thread rename"));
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
    let system_prompt = "Line one of the system prompt.\nLine two of the system prompt.\nLine three hidden until expanded.";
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
                Shape::Vec(children) => children.iter().find_map(|child| walk_shape(child, needle)),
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
    let user_rect = find_bubble_rect(&frame, palette.user.fill).expect("user bubble should render");
    let agent_rect =
        find_bubble_rect(&frame, palette.agent.fill).expect("agent bubble should render");
    let tool_rect = find_bubble_rect(&frame, palette.tool.fill).expect("tool bubble should render");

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
                Shape::Vec(children) => children.iter().find_map(|child| walk_shape(child, needle)),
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
    thread
        .entries
        .push(AgentChatEntry::new("You", "First question"));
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
fn chat_table_opens_the_thread_from_title_text_and_empty_row_space() {
    use crate::chat_view::ChatView;
    use crate::portal_tab_open::PortalTabOpen;
    use crate::portal_tab_target::PortalTabTarget;
    let context = Context::default();
    let (_cache, thread) = thread();
    let frame = |events: Vec<Event>| {
        let mut destination = None;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.style_mut().interaction.selectable_labels = true;
                destination = super::agent_chat_ui::show_chat_table(ui, &[&thread]);
            },
        );
        output.textures_delta.clear();
        (destination, text_shape_rects(&output))
    };
    frame(vec![]);
    let title = find_text_rect(&frame(vec![]).1, &thread.title).unwrap();
    for pos in [
        title.center(),
        Pos2::new(title.right() + 50.0, title.center().y),
    ] {
        frame(vec![pointer_move(pos), pointer_press(pos)]);
        let (open, _) = frame(vec![pointer_release(pos)]);
        assert_eq!(
            open,
            Some(PortalTabOpen::Current(PortalTabTarget::Chat {
                id: thread.id(),
                view: ChatView::Conversation,
            })),
            "click at {pos:?}"
        );
    }
}

#[test]
fn limits_popup_stays_open_while_changing_inheritance() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let mut frame = |events: Vec<Event>| {
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
                events,
                ..Default::default()
            },
            |ui| {
                super::agent_chat_thread_limits::show_thread_limits(
                    ui,
                    &mut thread,
                    None,
                    Some(262_144),
                )
            },
        );
        output.textures_delta.clear();
        text_shape_rects(&output)
    };
    let mut texts = frame(vec![]);
    for label in ["Limits", "Inherit model default", "Inherit default"] {
        let pos = find_text_rect(&texts, label)
            .unwrap_or_else(|| panic!("missing {label} in {texts:?}"))
            .center();
        frame(vec![pointer_move(pos), pointer_press(pos)]);
        frame(vec![pointer_release(pos)]);
        frame(vec![]);
        texts = frame(vec![]);
        assert!(
            find_text_rect(&texts, "Tool result share limit").is_some(),
            "closed after {label}"
        );
    }
    assert_eq!(thread.context_tokens_override, Some(262_144));
    assert!(thread.max_result_tokens_override.is_some());
}

#[test]
fn chat_header_divider_aligns_with_navigation_in_both_widths() {
    use crate::chat_view::ChatView;
    use crate::portal_page::PortalPage;
    use crate::portal_tab_target::PortalTabTarget;
    use crate::sidebar_state::SidebarState;
    let (_cache, mut thread) = thread();
    for mut sidebar in [SidebarState::expanded(), SidebarState::icons_only()] {
        let context = Context::default();
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                CancellationToken::new()
                    .with_scope(|scope| {
                        show_agent_chat_header_bar(
                            ui,
                            sidebar,
                            Some(&mut thread),
                            None,
                            None,
                            &scope,
                        );
                        eyre::Ok(())
                    })
                    .unwrap();
                super::agent_chat_ui::show_agent_chat_navigation(
                    ui,
                    PortalPage::AgentChat,
                    &mut sidebar,
                    0,
                    &PortalTabTarget::Chat {
                        id: thread.id(),
                        view: ChatView::Conversation,
                    },
                );
            },
        );
        output.textures_delta.clear();
        let dividers = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::LineSegment { points: [a, b], .. }
                    if a.x == b.x && a.x < 220.0 && (a.y - b.y).abs() > 30.0 =>
                {
                    Some(a.x)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(dividers.len(), 2, "{dividers:?}");
        assert!((dividers[0] - dividers[1]).abs() < 0.5, "{dividers:?}");
    }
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
                    show_agent_chat_header_bar(
                        ui,
                        crate::sidebar_state::SidebarState::expanded(),
                        Some(&mut thread),
                        None,
                        None,
                        &scope,
                    );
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

#[test]
fn right_aligned_user_message_does_not_expand_resizable_panel_width() {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_message;
    use super::agent_chat_transcript::show_system_prompt_bubble;
    use eframe::egui::Color32;
    use eframe::egui::Id;
    use eframe::egui::Margin;
    use eframe::egui::Panel;
    use eframe::egui::Pos2;
    use eframe::egui::Rect;
    use eframe::egui::ScrollArea;
    use eframe::egui::Vec2;
    use eframe::egui::Visuals;
    use std::time::Duration;

    let rate = AgentChatTokenRate::from_estimated(1, Duration::from_secs(1));
    for requested_width in [300.0_f32, 440.0] {
        let context = Context::default();
        context.set_visuals(Visuals::light());
        let palette = AgentChatBubblePalette::from_user_accent(
            Color32::from_rgb(0, 120, 212),
            &Visuals::light(),
        );
        let mut widths = Vec::new();
        for _ in 0..20 {
            let mut observed_width = 0.0;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
                    ..Default::default()
                },
                |ui| {
                    observed_width = Panel::right(Id::new("resizable-agent-chat-panel"))
                        .default_size(requested_width)
                        .min_size(280.0)
                        .resizable(true)
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .content_margin(Margin {
                                    right: 16,
                                    ..Margin::ZERO
                                })
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    show_system_prompt_bubble(
                                        ui,
                                        "Synthetic system prompt.",
                                        &palette,
                                    );
                                    show_message(
                                        ui,
                                        "You",
                                        "hello",
                                        &[],
                                        Some(1),
                                        rate,
                                        &palette,
                                        false,
                                    );
                                });
                        })
                        .response
                        .rect
                        .width();
                },
            );
            output.textures_delta.clear();
            widths.push(observed_width);
        }
        let first = widths[0];
        let last = widths[19];
        assert!(
            (last - first).abs() < 0.01,
            "panel width drifted from {first} to {last} at requested width {requested_width}: {widths:?}"
        );
    }
}

#[test]
fn tool_command_header_actions_and_view_modes_do_not_overlap_across_widths() -> eyre::Result<()> {
    use super::agent_chat_pipeline_review::AgentChatPipelineReview;
    use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::AgentApprovalRule;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Visuals;
    use std::time::Duration;

    let command = "az resource-group list --account personal --tenant personal";
    let stages = command
        .parse::<CloudTerrastodonShellExpression>()?
        .approval_evaluations(&AgentApprovalPolicy::default())?;
    let paired_result = AgentChatToolResult {
        index: 0,
        status: AgentChatToolResultStatus::Shared,
        model_text: Some("\"ok\"".to_owned()),
        estimated_response_tokens: None,
        execution_duration: None,
        output: CliOutput::facet("ok".to_owned()),
    };
    let rate = AgentChatTokenRate::from_ollama_eval(45, Duration::from_secs(1));
    let mut review = AgentChatPipelineReview::new(
        stages,
        None,
        OperationAuthorizationScopeContext::default(),
        true,
        AgentApprovalRule::Allow,
    );

    for width in [240.0_f32, 320.0, 420.0, 490.0, 640.0, 820.0] {
        let context = Context::default();
        context.set_visuals(Visuals::light());
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 900.0))),
                ..Default::default()
            },
            |ui| {
                ui.set_width(width);
                let _ = CancellationToken::new().with_scope(|scope| {
                    let mut navigation = None;
                    review.show_with_heading_color(
                        ui,
                        command,
                        rate,
                        Color32::WHITE,
                        None,
                        Some(&paired_result),
                        &scope,
                        &mut navigation,
                    );
                    eyre::Ok(())
                });
            },
        );
        output.textures_delta.clear();
        let rects = text_shape_rects(&output);
        assert_no_text_overlap(&rects, &format!("tool command header at width {width}"));

        if width == 820.0 {
            let header =
                find_text_rect(&rects, "Tool command").expect("Tool command heading should render");
            let copy = find_text_rect(&rects, "Copy command").expect("Copy command should render");
            assert!(
                copy.left() > header.right(),
                "Copy command {copy:?} should sit right of Tool command {header:?}"
            );
            assert!(
                (copy.center().y - header.center().y).abs() < 4.0,
                "Copy command {copy:?} should share the header row with Tool command {header:?}"
            );
            let header_bottom = header.bottom().max(copy.bottom());
            let views = ["CLI", "Tree", "Facet Pretty", "JSON"].map(|label| {
                find_text_rect(&rects, label)
                    .unwrap_or_else(|| panic!("{label:?} view toggle should render"))
            });
            for rect in views {
                assert!(
                    rect.top() >= header_bottom - 1.0,
                    "view toggle {rect:?} should sit below the header row ending at {header_bottom}"
                );
            }
            let row_top = views[0].top();
            for rect in &views {
                assert!(
                    (rect.top() - row_top).abs() < 1.0,
                    "view toggles should share one row: {views:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn bubble_header_actions_do_not_overlap_at_narrow_widths() -> eyre::Result<()> {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use super::agent_chat_transcript::show_message;
    use super::agent_chat_transcript::show_system_prompt_bubble;
    use eframe::egui::Visuals;

    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());
    let prompt = "Line one.\nLine two.\nLine three.\nLine four is hidden until expanded.";

    for width in [240.0_f32, 320.0, 420.0] {
        let context = Context::default();
        context.set_visuals(Visuals::light());
        let draw = |events, draw: &mut dyn FnMut(&mut eframe::egui::Ui)| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 600.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(width);
                    draw(ui);
                },
            );
            output.textures_delta.clear();
            output
        };

        let system = draw(vec![], &mut |ui| {
            show_system_prompt_bubble(ui, prompt, &palette);
        });
        let rects = text_shape_rects(&system);
        assert_no_text_overlap(&rects, &format!("system prompt at width {width}"));
        assert!(find_text_rect(&rects, "Copy").is_some());
        assert!(find_text_rect(&rects, "Show full").is_some());

        let first = draw(vec![], &mut |ui| {
            show_message(
                ui,
                "Assistant",
                "A short reply with **markdown**.",
                &[],
                None,
                None,
                &palette,
                false,
            );
        });
        let bubble =
            find_filled_rect(&first, palette.agent.fill).expect("assistant bubble should render");
        let hovered = draw(vec![Event::PointerMoved(bubble.center())], &mut |ui| {
            show_message(
                ui,
                "Assistant",
                "A short reply with **markdown**.",
                &[],
                None,
                None,
                &palette,
                false,
            );
        });
        let rects = text_shape_rects(&hovered);
        assert_no_text_overlap(&rects, &format!("hovered message at width {width}"));
        assert!(find_text_rect(&rects, "Copy").is_some());
        assert!(find_text_rect(&rects, "Plain text").is_some());

        let mut entries = [
            AgentChatEntry::tool_command("az rg list --account personal".to_owned()),
            {
                let mut entry = AgentChatEntry::new("Tool", "Command failed: synthetic");
                entry.model_text = Some("Command failed: synthetic (shortened)".to_owned());
                entry
            },
        ];
        let tool = draw(vec![], &mut |ui| {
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
        });
        let rects = text_shape_rects(&tool);
        assert_no_text_overlap(&rects, &format!("tool message at width {width}"));
        assert!(find_text_rect(&rects, "Copy with command").is_some());
        assert!(find_text_rect(&rects, "Sent to model").is_some());
    }
    Ok(())
}

fn text_shape_rects(output: &FullOutput) -> Vec<(String, Rect)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Text(text) => {
                let rect = text.visual_bounding_rect();
                if !text.galley.text().is_empty() && rect.is_finite() && rect.is_positive() {
                    out.push((text.galley.text().to_owned(), rect));
                }
            }
            Shape::Vec(children) => {
                for child in children {
                    walk(child, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn assert_no_text_overlap(rects: &[(String, Rect)], scenario: &str) {
    for (index, (text_a, a)) in rects.iter().enumerate() {
        for (text_b, b) in &rects[index + 1..] {
            let overlap = a.intersect(*b);
            assert!(
                overlap.width() <= 0.5 || overlap.height() <= 0.5,
                "{scenario}: {text_a:?} {a:?} overlaps {text_b:?} {b:?}"
            );
        }
    }
}

fn find_text_rect(rects: &[(String, Rect)], needle: &str) -> Option<Rect> {
    rects
        .iter()
        .find(|(text, _)| text == needle)
        .map(|(_, rect)| *rect)
}

fn find_filled_rect(output: &FullOutput, fill: Color32) -> Option<Rect> {
    fn walk(shape: &Shape, fill: Color32) -> Option<Rect> {
        match shape {
            Shape::Rect(rect) if rect.fill == fill => Some(rect.rect),
            Shape::Vec(children) => children.iter().find_map(|child| walk(child, fill)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| walk(&clipped.shape, fill))
}

fn run_composer_panel_frame(
    context: &Context,
    thread: &mut AgentChatThread,
    pane_size: Vec2,
    pixels_per_point: f32,
    events: Vec<Event>,
) -> (f32, FullOutput) {
    let mut panel_height = 0.0;
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, pane_size)),
        focused: true,
        events,
        ..Default::default()
    };
    input.viewports.insert(
        ViewportId::ROOT,
        ViewportInfo {
            native_pixels_per_point: Some(pixels_per_point),
            ..Default::default()
        },
    );
    let mut output = context.run_ui(input, |ui| {
        let before = ui.available_rect_before_wrap();
        let _ = CancellationToken::new()
            .with_scope(|scope| {
                eyre::Ok(show_composer_panel(
                    ui,
                    thread,
                    &scope,
                    &mut None,
                    &mut None,
                    Margin {
                        right: 16,
                        ..Margin::ZERO
                    },
                ))
            })
            .unwrap();
        let after = ui.available_rect_before_wrap();
        panel_height = before.height() - after.height();
    });
    output.textures_delta.clear();
    (panel_height, output)
}

fn find_composer_rounded_border(output: &FullOutput) -> Option<(Rect, Rect)> {
    fn walk(shape: &Shape, clip: Rect) -> Option<(Rect, Rect)> {
        match shape {
            Shape::Rect(rect)
                if rect.corner_radius == CornerRadius::same(10) && rect.stroke.width > 0.0 =>
            {
                Some((rect.rect, clip))
            }
            Shape::Vec(children) => children.iter().find_map(|child| walk(child, clip)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| walk(&clipped.shape, clipped.clip_rect))
}

fn find_text_with_clip(output: &FullOutput, needle: &str) -> Option<(Rect, Rect)> {
    fn walk(shape: &Shape, clip: Rect, needle: &str) -> Option<(Rect, Rect)> {
        match shape {
            Shape::Text(text) if text.galley.text() == needle => {
                Some((Rect::from_min_size(text.pos, text.galley.size()), clip))
            }
            Shape::Vec(children) => children.iter().find_map(|child| walk(child, clip, needle)),
            _ => None,
        }
    }
    output
        .shapes
        .iter()
        .find_map(|clipped| walk(&clipped.shape, clipped.clip_rect, needle))
}

fn has_full_width_horizontal_separator(output: &FullOutput, min_width: f32) -> bool {
    fn walk(shape: &Shape, min_width: f32) -> bool {
        match shape {
            Shape::LineSegment { points, stroke } => {
                stroke.width > 0.0
                    && (points[0].y - points[1].y).abs() < 0.5
                    && (points[1].x - points[0].x).abs() >= min_width
            }
            Shape::Vec(children) => children.iter().any(|child| walk(child, min_width)),
            _ => false,
        }
    }
    output
        .shapes
        .iter()
        .any(|clipped| walk(&clipped.shape, min_width))
}

#[test]
fn composer_panel_expands_for_multiline_draft_without_scrolling_or_separator() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let pane_size = Vec2::new(600.0, 600.0);

    let (empty_height, _) = run_composer_panel_frame(&context, &mut thread, pane_size, 2.0, vec![]);
    thread.draft = concat!(
        "each project inside the Team D-Man organization.\n",
        " /fɹɜ˞itʃpɹɑdʒɛktɪ̃nsaɪdðətʰĩmtĩmænɔɹɡənəzeɪʃən/\n",
        "List the pipelines and\n",
        " /lɪstðəpʰaɪplaɪnzænd/\n",
        "work items and repositories.\n",
        " /wɜ˞kaɪtəmzændɹɪpɑzətɔɹiz/\n",
    )
    .to_owned();

    let mut panel_height = 0.0;
    let mut output = FullOutput::default();
    for _ in 0..4 {
        (panel_height, output) =
            run_composer_panel_frame(&context, &mut thread, pane_size, 2.0, vec![]);
    }

    assert!(
        panel_height > empty_height + 20.0,
        "multiline draft should expand composer panel height ({panel_height}) beyond empty ({empty_height})"
    );
    assert!(
        !has_full_width_horizontal_separator(&output, pane_size.x * 0.8),
        "non-resizable composer panel should not draw a horizontal splitter line above the rounded card"
    );

    let (border_rect, border_clip) =
        find_composer_rounded_border(&output).expect("composer rounded border should be drawn");
    assert!(
        border_rect.top() >= border_clip.top() - 1.0
            && border_rect.bottom() <= border_clip.bottom() + 1.0,
        "composer border {border_rect:?} should not be clipped by {border_clip:?}"
    );

    let (draft_rect, draft_clip) =
        find_text_with_clip(&output, &thread.draft).expect("draft galley should be painted");
    assert!(
        draft_rect.top() >= draft_clip.top() - 1.0
            && draft_rect.bottom() <= draft_clip.bottom() + 1.0,
        "7-line draft {draft_rect:?} should fit inside {draft_clip:?} without vertical scrolling"
    );

    let (send_rect, send_clip) =
        find_text_with_clip(&output, "Send").expect("Send button should be painted");
    assert!(
        send_rect.top() >= send_clip.top() - 1.0 && send_rect.bottom() <= send_clip.bottom() + 1.0,
        "Send button {send_rect:?} should remain unclipped inside {send_clip:?}"
    );
}

#[test]
fn composer_panel_recovers_after_dpi_and_height_shrink_back_to_main_monitor() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    thread.draft = concat!(
        "each project inside the Team D-Man organization.\n",
        " /fɹɜ˞itʃpɹɑdʒɛktɪ̃nsaɪdðətʰĩmtĩmænɔɹɡənəzeɪʃən/\n",
        "List the pipelines and\n",
        " /lɪstðəpʰaɪplaɪnzænd/\n",
        "work items and repositories.\n",
        " /wɜ˞kaɪtəmzændɹɪpɑzətɔɹiz/\n",
    )
    .to_owned();

    // Start on main 200% DPI monitor.
    let main_size = Vec2::new(600.0, 600.0);
    for _ in 0..3 {
        let _ = run_composer_panel_frame(&context, &mut thread, main_size, 2.0, vec![]);
    }

    // Move to a shorter 100% DPI side monitor so internal text scrolling activates, and scroll down.
    let side_size = Vec2::new(600.0, 200.0);
    let mut side_output = FullOutput::default();
    for _ in 0..3 {
        (_, side_output) = run_composer_panel_frame(&context, &mut thread, side_size, 1.0, vec![]);
    }
    let (side_border, side_border_clip) =
        find_composer_rounded_border(&side_output).expect("composer border on side monitor");
    assert!(
        side_border.top() >= side_border_clip.top() - 1.0
            && side_border.bottom() <= side_border_clip.bottom() + 1.0,
        "even when internally scrolling on a short side monitor, the rounded border {side_border:?} must not clip against {side_border_clip:?}"
    );
    let wheel_pos = Pos2::new(side_border.center().x, side_border.top() + 24.0);
    let _ = run_composer_panel_frame(
        &context,
        &mut thread,
        side_size,
        1.0,
        vec![
            pointer_move(wheel_pos),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -80.0),
                phase: TouchPhase::Move,
                modifiers: Modifiers::NONE,
            },
        ],
    );

    // Move back to main 200% DPI monitor: composer must expand back and stop scrolling.
    let mut main_output = FullOutput::default();
    for _ in 0..4 {
        (_, main_output) = run_composer_panel_frame(&context, &mut thread, main_size, 2.0, vec![]);
    }
    let (draft_rect, draft_clip) = find_text_with_clip(&main_output, &thread.draft)
        .expect("draft galley after returning to main monitor");
    assert!(
        draft_rect.top() >= draft_clip.top() - 1.0
            && draft_rect.bottom() <= draft_clip.bottom() + 1.0,
        "returning to main monitor should unclip and unscroll the draft: {draft_rect:?} vs {draft_clip:?}"
    );
    let (border_rect, border_clip) = find_composer_rounded_border(&main_output)
        .expect("composer border after returning to main monitor");
    assert!(
        border_rect.top() >= border_clip.top() - 1.0
            && border_rect.bottom() <= border_clip.bottom() + 1.0,
        "composer border {border_rect:?} should remain fully visible inside {border_clip:?}"
    );
}

#[test]
fn composer_panel_caps_very_long_draft_and_shrinks_back_when_cleared() {
    let context = Context::default();
    let (_cache, mut thread) = thread();
    let pane_size = Vec2::new(600.0, 500.0);

    let (empty_height, _) = run_composer_panel_frame(&context, &mut thread, pane_size, 1.0, vec![]);
    thread.draft = (1..=30)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n");

    let mut tall_height = 0.0;
    let mut tall_output = FullOutput::default();
    for _ in 0..4 {
        (tall_height, tall_output) =
            run_composer_panel_frame(&context, &mut thread, pane_size, 1.0, vec![]);
    }
    assert!(
        tall_height <= pane_size.y * 0.50 + 1.0,
        "very long draft should cap composer panel height ({tall_height}) to preserve transcript space"
    );
    let (border_rect, border_clip) =
        find_composer_rounded_border(&tall_output).expect("composer border for 30-line draft");
    assert!(
        border_rect.top() >= border_clip.top() - 1.0
            && border_rect.bottom() <= border_clip.bottom() + 1.0,
        "30-line draft should scroll text internally without clipping border {border_rect:?} against {border_clip:?}"
    );
    let (send_rect, send_clip) =
        find_text_with_clip(&tall_output, "Send").expect("Send button for 30-line draft");
    assert!(
        send_rect.top() >= send_clip.top() - 1.0 && send_rect.bottom() <= send_clip.bottom() + 1.0,
        "Send button {send_rect:?} must stay pinned and unclipped inside {send_clip:?}"
    );

    thread.draft.clear();
    let mut cleared_height = 0.0;
    for _ in 0..4 {
        (cleared_height, _) =
            run_composer_panel_frame(&context, &mut thread, pane_size, 1.0, vec![]);
    }
    assert!(
        (cleared_height - empty_height).abs() <= 2.0,
        "clearing the draft should shrink the composer panel back from {tall_height} to ~{empty_height}, got {cleared_height}"
    );
}

#[test]
fn tool_error_after_scrolling_keeps_the_azure_denial_visible() {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use eframe::egui::{ScrollArea, Visuals};

    let context = Context::default();
    let palette = AgentChatBubblePalette::from_user_accent(Color32::BLUE, &Visuals::light());
    let command = "azure resource-group list";
    let cause = "agent Azure commands require an explicit --tenant";
    let report = DiagnosticReport::new(
        eyre::eyre!("{cause}")
            .wrap_err("Preparing shell stage 1 (`azure resource-group list`)")
            .wrap_err("Command could not be prepared"),
    );
    let mut tool = AgentChatEntry::new("Tool", format!("{report}"));
    tool.model_text = Some(cause.into());
    tool.diagnostic = Some(report);
    let mut entries = [AgentChatEntry::tool_command(command.to_owned()), tool];
    let draw = |entries: &mut [AgentChatEntry]| {
        context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1328.0, 450.0))),
                ..Default::default()
            },
            |ui| {
                let _ = CancellationToken::new().with_scope(|scope| {
                    ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                        ui.add_space(800.0);
                        for index in 0..entries.len() {
                            let (before, rest) = entries.split_at_mut(index);
                            let (entry, after) = rest.split_first_mut().unwrap();
                            ui.push_id(index, |ui| {
                                show_entry(ui, before, entry, after, &palette, &scope, &mut None);
                            });
                        }
                    });
                    eyre::Ok(())
                });
            },
        )
    };
    draw(&mut entries).textures_delta.clear();
    let mut output = draw(&mut entries);
    output.textures_delta.clear();
    let visible = output.shapes.iter().find_map(|clipped| {
        let Shape::Text(text) = &clipped.shape else {
            return None;
        };
        text.galley
            .text()
            .contains(cause)
            .then(|| clipped.clip_rect.intersect(text.visual_bounding_rect()))
    });
    assert!(
        visible.is_some_and(|rect| rect.height() > 20.0),
        "expected visible multiline denial, got {visible:?}"
    );
}

#[test]
fn tool_error_renders_diagnostic_report_view_and_tool_command_shows_captured_logs() {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_transcript::show_entry;
    use eframe::egui::Visuals;
    use std::sync::Arc;
    use std::time::SystemTime;

    let context = Context::default();
    context.set_visuals(Visuals::light());
    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());

    let run_id = AgentChatToolLogs::next_run_id();
    let capture = LogBuffer::new();
    capture.push(LogRecord {
        timestamp: SystemTime::now(),
        level: LogLevel::Warn,
        target: Arc::from("cloud_terrastodon_rest"),
        message: Arc::from("retrying azure devops request"),
        fields: Vec::new(),
        spans: vec![LogSpan {
            name: Arc::from("agent_tool_call"),
            fields: vec![("run_id".to_owned(), LogValue::Text(run_id.to_string()))],
        }],
        file: None,
        line: None,
    });

    let mut command_entry = AgentChatEntry::tool_command_with_rate_and_logs(
        "azure dev-ops build definition list".to_owned(),
        None,
        Some(AgentChatToolLogs::new(run_id, 0)),
    );
    command_entry
        .tool_logs
        .as_mut()
        .unwrap()
        .poll(&capture, true);

    let report = DiagnosticReport::new(
        eyre::eyre!("missing field `is_hosted` in type `AzureDevOpsAgentPoolReference`")
            .wrap_err("Deserializing REST response"),
    );
    let mut error_entry = AgentChatEntry::new("Tool", format!("Command failed\n\n{report}"));
    error_entry.diagnostic = Some(report);

    let mut entries = [command_entry, error_entry];
    let mut output = context.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
            ..Default::default()
        },
        |ui| {
            let _ = CancellationToken::new().with_scope(|scope| {
                for index in 0..entries.len() {
                    let (before, rest) = entries.split_at_mut(index);
                    let (entry, after) = rest.split_first_mut().unwrap();
                    let _ = show_entry(ui, before, entry, after, &palette, &scope, &mut None);
                }
                eyre::Ok(())
            });
        },
    );
    output.textures_delta.clear();

    assert!(
        find_filled_rect(&output, Color32::from_gray(30)).is_some(),
        "tool failure diagnostic should render inside the dark DiagnosticReportView frame"
    );
    let texts = text_shape_rects(&output);
    assert!(
        texts.iter().any(|(text, _)| text == "Logs"),
        "tool command with captured span logs should render the Logs collapsing section"
    );
    assert!(
        !texts
            .iter()
            .any(|(text, _)| text.contains("retrying azure devops request")),
        "captured tool logs should be collapsed until opened"
    );
    assert!(
        texts
            .iter()
            .any(|(text, _)| text.contains("Deserializing REST response")),
        "diagnostic cause chain should render inside the tool error bubble"
    );
}

#[test]
fn pending_approval_response_builder_has_no_overlap_or_width_growth() -> eyre::Result<()> {
    use super::agent_chat_bubble_palette::AgentChatBubblePalette;
    use super::agent_chat_pipeline_review::AgentChatPipelineReview;
    use super::agent_chat_transcript::show_entry;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::AgentApprovalRule;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Event;
    use eframe::egui::Visuals;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;
    use tokio::sync::mpsc;

    let command = "az resource-group list --account personal --tenant personal";
    let scope_context = OperationAuthorizationScopeContext::default()
        .with_thread_id("thread-layout")
        .with_turn_id("turn-1")
        .with_tool_call_id("call-1");
    let palette =
        AgentChatBubblePalette::from_user_accent(Color32::from_rgb(0, 120, 212), &Visuals::light());

    for width in [300.0_f32, 420.0, 640.0, 820.0] {
        let stages = command
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?;
        let (actions, _rx) = mpsc::unbounded_channel();
        let review = AgentChatPipelineReview::new(
            stages,
            Some(actions),
            scope_context.clone(),
            true,
            AgentApprovalRule::Allow,
        );
        let mut entry = AgentChatEntry::tool_command(command.to_owned());
        entry.pipeline_review = Some(review);

        let context = Context::default();
        context.set_visuals(Visuals::light());
        context.enable_accesskit();

        let draw = |entry: &mut AgentChatEntry, events: Vec<Event>| {
            let mut max_right = 0.0_f32;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 900.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(width);
                    let _ = CancellationToken::new().with_scope(|scope| {
                        let _ = show_entry(ui, &[], entry, &[], &palette, &scope, &mut None);
                        max_right = ui.min_rect().right();
                        eyre::Ok(())
                    });
                },
            );
            output.textures_delta.clear();
            (output, max_right)
        };

        // Switch Grant -> Scoped permit (richest Permit variant) and verify zero text overlap.
        let (first, _) = draw(&mut entry, Vec::new());
        assert_no_text_overlap(
            &text_shape_rects(&first),
            &format!("pending Permit Once at width {width}"),
        );
        let tree = first.platform_output.accesskit_update.unwrap();
        let (grant_id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.value() == Some("Once"))
            .expect("Grant selector should render");
        let (opened, _) = draw(
            &mut entry,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *grant_id,
                data: None,
            })],
        );
        let opened_tree = opened.platform_output.accesskit_update.unwrap();
        let (scoped_id, _) = opened_tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Scoped permit"))
            .expect("Scoped permit option should render");
        let _ = draw(
            &mut entry,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *scoped_id,
                data: None,
            })],
        );

        let (settled, baseline_right) = draw(&mut entry, Vec::new());
        let settled_rects = text_shape_rects(&settled);
        assert_no_text_overlap(
            &settled_rects,
            &format!("pending Permit Scoped permit at width {width}"),
        );
        let row_labels = [
            "Decision",
            "Grant",
            "Scope",
            "Arguments",
            "Valid for",
            "Timeout",
            "Call budget",
            "After running",
        ];
        let mut previous_y = f32::NEG_INFINITY;
        for label in row_labels {
            let rect = find_text_rect(&settled_rects, label)
                .unwrap_or_else(|| panic!("expected row label {label:?} at width {width}"));
            assert!(
                rect.top() > previous_y,
                "row label {label:?} ({rect:?}) should sit below previous row ({previous_y}) at width {width}"
            );
            previous_y = rect.top();
        }
        for frame_index in 0..8 {
            let (_, right) = draw(&mut entry, Vec::new());
            assert!(
                (right - baseline_right).abs() < 0.5,
                "width drifted on frame {frame_index} at pane width {width}: {baseline_right} -> {right}"
            );
        }

        // Switch Decision -> Deny and verify zero text overlap and stable width.
        let (before_deny, _) = draw(&mut entry, Vec::new());
        let tree = before_deny.platform_output.accesskit_update.unwrap();
        let (decision_id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.value() == Some("Permit"))
            .expect("Decision selector should render");
        let (opened_decision, _) = draw(
            &mut entry,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *decision_id,
                data: None,
            })],
        );
        let decision_tree = opened_decision.platform_output.accesskit_update.unwrap();
        let (deny_id, _) = decision_tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Deny"))
            .expect("Deny option should render");
        let _ = draw(
            &mut entry,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *deny_id,
                data: None,
            })],
        );
        let (deny_frame, deny_right) = draw(&mut entry, Vec::new());
        assert_no_text_overlap(
            &text_shape_rects(&deny_frame),
            &format!("pending Deny at width {width}"),
        );
        for frame_index in 0..8 {
            let (_, right) = draw(&mut entry, Vec::new());
            assert!(
                (right - deny_right).abs() < 0.5,
                "Deny width drifted on frame {frame_index} at pane width {width}: {deny_right} -> {right}"
            );
        }
    }
    Ok(())
}
