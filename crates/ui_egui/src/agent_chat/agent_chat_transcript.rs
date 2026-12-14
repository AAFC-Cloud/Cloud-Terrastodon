use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_bubble_style::AgentChatBubbleStyle;
use super::agent_chat_composer::show_thumbnail;
use super::agent_chat_entry::AgentChatEntry;
use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_message_body::show_markdown;
use super::agent_chat_message_body::show_terminal_text;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_thread::AgentChatThread;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_logs::AgentChatToolLogs;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::agent_chat_transcript_mode::AgentChatTranscriptMode;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::format_token_count::format_token_count;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_shell::ShellShapeType;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::TextStyle;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::Result;
use std::collections::BTreeSet;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

const BUBBLE_MARGIN: Margin = Margin::symmetric(12, 9);

pub(super) fn conversation_text(
    thread: &AgentChatThread,
    mode: AgentChatTranscriptMode,
    selected: Option<&BTreeSet<usize>>,
    scope: &CancellationScope,
) -> Result<String> {
    let mut transcript = String::new();
    for (index, entry) in thread.entries.iter().enumerate() {
        scope.bail_if_cancelled()?;
        if selected.is_some_and(|indices| !indices.contains(&index)) {
            continue;
        }
        if mode == AgentChatTranscriptMode::ModelSent
            && (matches!(entry.label, "Error" | "Stopped")
                || (entry.label == "Tool" && entry.model_text.is_none()))
        {
            continue;
        }
        append_heading(&mut transcript, entry.label);
        if let Some(review) = &entry.pipeline_review {
            if mode == AgentChatTranscriptMode::ModelSent {
                transcript.push_str(&plain_message_text(&entry.text));
            } else {
                review.write_transcript(&mut transcript);
                transcript.truncate(transcript.trim_end_matches('\n').len());
            }
        } else if let Some(result) = &entry.tool_result {
            if mode == AgentChatTranscriptMode::ModelSent {
                if let Some(sent) = &result.model_text {
                    transcript.push_str(sent);
                } else {
                    transcript.push_str(&format!("(Not sent to model · {})", result.summary()));
                }
            } else {
                transcript.push_str(&result.summary());
                let result_json = match mode {
                    AgentChatTranscriptMode::Summaries => Ok(None),
                    AgentChatTranscriptMode::Results => {
                        result.output.render(Some(OutputFormat::Json), false, scope)
                    }
                    AgentChatTranscriptMode::Shapes => {
                        if let Some(value) = result.output.peek_facet() {
                            ShellShapeType::describe(value.shape(), 3, scope)
                                .and_then(|shapes| Ok(Some(facet_json::to_string_pretty(&shapes)?)))
                        } else {
                            transcript.push_str("\n\nShape unavailable.");
                            Ok(None)
                        }
                    }
                    AgentChatTranscriptMode::ModelSent => unreachable!(),
                };
                match result_json {
                    Ok(Some(json)) => {
                        transcript.push_str("\n\n```json\n");
                        transcript.push_str(&json);
                        transcript.push_str("\n```");
                    }
                    Ok(None) => {}
                    Err(error) => {
                        scope.bail_if_cancelled()?;
                        transcript.push_str("\n\nCould not render tool result\n\n");
                        transcript.push_str(&plain_message_text(&format!("{error:#}")));
                    }
                }
            }
        } else if mode == AgentChatTranscriptMode::ModelSent
            && let Some(sent) = &entry.model_text
        {
            transcript.push_str(sent);
        } else {
            transcript.push_str(&plain_message_text(&entry.text));
        }
    }
    if selected.is_none() && !thread.preview.is_empty() {
        append_heading(&mut transcript, "Assistant");
        transcript.push_str(&plain_message_text(&thread.preview));
    }
    Ok(transcript)
}

fn append_heading(transcript: &mut String, label: &str) {
    if !transcript.is_empty() {
        transcript.push_str("\n\n");
    }
    transcript.push_str("## ");
    transcript.push_str(label);
    transcript.push_str("\n\n");
}

/// Width needed to lay out `labels` as a single row of framed buttons,
/// including their padding, the spacing between them, and the gap that
/// separates them from the header's left content.
///
/// A small safety margin absorbs font rounding and button strokes so the
/// measured width never lands one pixel short of the painted controls.
pub(super) fn bubble_header_actions_width(ui: &Ui, labels: &[&str]) -> f32 {
    if labels.is_empty() {
        return 0.0;
    }
    let font = TextStyle::Button.resolve(ui.style());
    let spacing = ui.spacing();
    let text_width: f32 = labels
        .iter()
        .map(|label| {
            ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap((*label).to_owned(), font.clone(), Color32::TRANSPARENT)
                    .size()
                    .x
            })
        })
        .sum();
    // One leading gap plus the gaps between labels.
    let gaps = labels.len() as f32 * spacing.item_spacing.x;
    text_width + labels.len() as f32 * 2.0 * spacing.button_padding.x + gaps + 4.0
}

/// Renders a bubble header's left content together with its actions.
///
/// Actions stay right-aligned on the header line when the left content fits on
/// a single line and the remaining width can hold them. Otherwise they are
/// rendered on their own wrapping row, so they can never paint over the left
/// content at narrow widths. `wrap_actions` lets a caller skip that second row
/// when none of its actions would be visible.
pub(super) fn show_bubble_header_with_actions(
    ui: &mut Ui,
    actions_width: f32,
    wrap_actions: bool,
    left: impl FnOnce(&mut Ui),
    actions: impl FnOnce(&mut Ui),
) {
    let mut actions = Some(actions);
    let mut fits_inline = false;
    ui.horizontal_wrapped(|ui| {
        let start_y = ui.cursor().min.y;
        left(ui);
        fits_inline = (ui.cursor().min.y - start_y).abs() < 1.0
            && ui.max_rect().right() - ui.cursor().min.x >= actions_width;
        if fits_inline && let Some(actions) = actions.take() {
            ui.with_layout(Layout::right_to_left(Align::Center), actions);
        }
    });
    if let Some(actions) = actions
        && wrap_actions
    {
        ui.horizontal_wrapped(actions);
    }
}

pub(super) fn show_system_prompt_bubble(
    ui: &mut Ui,
    prompt: &str,
    palette: &AgentChatBubblePalette,
) {
    let available = ui.available_width().max(1.0);
    let width = (available * 0.82).min(720.0).max(available.min(280.0));
    let expanded_id = ui.make_persistent_id("system-prompt-expanded");
    let mut expanded = ui
        .data(|data| data.get_temp::<bool>(expanded_id))
        .unwrap_or_default();
    let (preview, truncated) = system_prompt_preview_snippet(prompt);
    let tokens = estimate_text_tokens(prompt);

    show_aligned_bubble(ui, Align::Center, width, palette.system, |ui| {
        let mut action_labels = vec!["Copy"];
        if truncated {
            action_labels.push(if expanded { "Hide" } else { "Show full" });
        }
        let actions_width = bubble_header_actions_width(ui, &action_labels);
        show_bubble_header_with_actions(
            ui,
            actions_width,
            true,
            |ui| {
                ui.label(
                    RichText::new("System prompt")
                        .strong()
                        .color(palette.system.label),
                );
                ui.weak(format!("≈{} text tokens", format_token_count(tokens)))
                    .on_hover_text("Estimate for the system prompt text sent for this thread.");
            },
            |ui| {
                if ui
                    .add(Button::new("Copy").frame_when_inactive(false))
                    .clicked()
                {
                    ui.ctx().copy_text(prompt.to_owned());
                }
                if truncated
                    && ui
                        .add(
                            Button::new(if expanded { "Hide" } else { "Show full" })
                                .frame_when_inactive(false),
                        )
                        .clicked()
                {
                    expanded = !expanded;
                    ui.data_mut(|data| data.insert_temp(expanded_id, expanded));
                }
            },
        );
        if expanded || !truncated {
            ui.add(Label::new(prompt).wrap().selectable(true));
        } else {
            let response = ui
                .add(
                    Label::new(RichText::new(preview).weak())
                        .wrap()
                        .sense(Sense::click()),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Click to show the full system prompt");
            if response.clicked() {
                ui.data_mut(|data| data.insert_temp(expanded_id, true));
            }
        }
    });
}

fn system_prompt_preview_snippet(prompt: &str) -> (String, bool) {
    const MAX_PREVIEW_LINES: usize = 2;
    const MAX_PREVIEW_CHARS: usize = 220;

    let normalized = prompt.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let joined = lines
        .iter()
        .take(MAX_PREVIEW_LINES)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let mut truncated = lines.len() > MAX_PREVIEW_LINES;
    let mut snippet = String::new();
    for (index, ch) in joined.chars().enumerate() {
        if index >= MAX_PREVIEW_CHARS {
            truncated = true;
            break;
        }
        snippet.push(ch);
    }
    if truncated {
        let trimmed = snippet.trim_end();
        let mut out = trimmed.to_owned();
        out.push('…');
        (out, true)
    } else {
        (snippet, false)
    }
}

fn preceding_tool_command(before: &[AgentChatEntry]) -> Option<&str> {
    for entry in before.iter().rev() {
        if entry.label == "Tool command" {
            return Some(entry.text.as_str());
        }
        if !matches!(entry.label, "Tool" | "Tool result") {
            return None;
        }
    }
    None
}

fn following_tool_outcome(
    after: &[AgentChatEntry],
) -> (Option<&str>, Option<&AgentChatToolResult>) {
    let mut paired_error = None;
    let mut paired_result = None;
    for entry in after {
        if entry.label == "Tool" {
            paired_error.get_or_insert(entry.text.as_str());
        } else if entry.label == "Tool result" {
            paired_result = paired_result.or(entry.tool_result.as_ref());
        } else {
            break;
        }
    }
    (paired_error, paired_result)
}

pub(super) fn show_entry(
    ui: &mut Ui,
    before: &[AgentChatEntry],
    entry: &mut AgentChatEntry,
    after: &[AgentChatEntry],
    palette: &AgentChatBubblePalette,
    scope: &CancellationScope,
    navigation: &mut Option<PortalTabOpen>,
) -> Option<AgentChatTranscriptAction> {
    let available = ui.available_width().max(1.0);
    let tool_width = (available * 0.88).min(880.0).max(available.min(280.0));
    if let Some(review) = &mut entry.pipeline_review {
        let (paired_error, paired_result) = following_tool_outcome(after);
        return show_aligned_bubble(ui, Align::Min, tool_width, palette.tool, |ui| {
            let action = review.show_with_heading_color(
                ui,
                &entry.text,
                entry.token_rate,
                palette.tool.label,
                paired_error,
                paired_result,
                scope,
                navigation,
            );
            if let Some(logs) = &mut entry.tool_logs {
                logs.show(ui);
            }
            action
        })
        .1;
    }
    if let Some(result) = &entry.tool_result {
        let preceding_command = preceding_tool_command(before);
        show_aligned_bubble(ui, Align::Min, tool_width, palette.tool, |ui| {
            result.show(ui, preceding_command, scope, navigation);
        });
        return None;
    }
    let preceding_command = (entry.label == "Tool")
        .then(|| preceding_tool_command(before))
        .flatten();
    let paired_error = (entry.label == "Tool command")
        .then(|| following_tool_outcome(after).0)
        .flatten();
    show_message_with_pairing(
        ui,
        entry.label,
        &entry.text,
        entry.model_text.as_deref(),
        entry.diagnostic.as_ref(),
        entry.tool_logs.as_mut(),
        &entry.thumbnails,
        entry.estimated_text_tokens,
        entry.token_rate,
        preceding_command,
        paired_error,
        palette,
        false,
    );
    None
}

#[allow(
    clippy::too_many_arguments,
    reason = "Standalone message rendering accepts explicit label, content, metrics, and palette fields."
)]
pub(super) fn show_message(
    ui: &mut Ui,
    label: &str,
    text: &str,
    thumbnails: &[TextureHandle],
    estimated_text_tokens: Option<u64>,
    token_rate: Option<AgentChatTokenRate>,
    palette: &AgentChatBubblePalette,
    streaming: bool,
) {
    show_message_with_pairing(
        ui,
        label,
        text,
        None,
        None,
        None,
        thumbnails,
        estimated_text_tokens,
        token_rate,
        None,
        None,
        palette,
        streaming,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Bubble rendering receives the explicit message fields and optional tool command/error pairing."
)]
pub(super) fn show_message_with_pairing(
    ui: &mut Ui,
    label: &str,
    text: &str,
    model_text: Option<&str>,
    diagnostic: Option<&DiagnosticReport>,
    tool_logs: Option<&mut AgentChatToolLogs>,
    thumbnails: &[TextureHandle],
    estimated_text_tokens: Option<u64>,
    token_rate: Option<AgentChatTokenRate>,
    preceding_command: Option<&str>,
    paired_error: Option<&str>,
    palette: &AgentChatBubblePalette,
    streaming: bool,
) {
    let rect_id = ui.make_persistent_id("message-rect");
    let plain_id = ui.make_persistent_id("plain-message");
    let model_view_id = ui.make_persistent_id("model-sent-message");
    let hovered = ui
        .data(|data| data.get_temp::<Rect>(rect_id))
        .is_some_and(|rect| ui.rect_contains_pointer(rect));
    let mut plain = ui
        .data(|data| data.get_temp::<bool>(plain_id))
        .unwrap_or_default();
    let model_text_differs = model_text.is_some_and(|sent| sent != plain_message_text(text));
    let mut showing_model_text = model_text_differs
        && ui
            .data(|data| data.get_temp::<bool>(model_view_id))
            .unwrap_or_default();
    let local_only =
        matches!(label, "Error" | "Stopped") || (label == "Tool" && model_text.is_none());

    let (alignment, style, width_fraction, width_cap) = match label {
        "You" => (Align::Max, palette.user, 0.78, 740.0),
        "Tool" | "Tool command" => (Align::Min, palette.tool, 0.88, 880.0),
        "Stopped" => (Align::Center, palette.system, 0.72, 560.0),
        "Error" => (Align::Min, palette.error, 0.84, 820.0),
        _ => (Align::Min, palette.agent, 0.84, 820.0),
    };
    let bubble_width = preferred_bubble_width(
        ui,
        label,
        text,
        diagnostic.is_some(),
        thumbnails,
        estimated_text_tokens,
        token_rate,
        width_fraction,
        width_cap,
        streaming,
        style.stroke.width,
    );

    let (bubble_rect, ()) = show_aligned_bubble(ui, alignment, bubble_width, style, |ui| {
        let copy_body = |use_model_text: bool| {
            if use_model_text && let Some(sent) = model_text {
                sent.to_owned()
            } else {
                plain_message_text(text)
            }
        };
        let show_paired_copy = preceding_command.is_some() || paired_error.is_some();
        let any_action_visible = hovered || show_paired_copy || model_text_differs;
        let formatted_label = if matches!(label, "Tool" | "Tool command" | "Error") {
            "Formatted"
        } else {
            "Markdown"
        };
        let model_view_label = if showing_model_text {
            "Full view"
        } else {
            "Sent to model"
        };
        let plain_toggle_label = if plain { formatted_label } else { "Plain text" };
        let mut action_labels = vec!["Copy"];
        if show_paired_copy {
            action_labels.push(if preceding_command.is_some() {
                "Copy with command"
            } else {
                "Copy with error"
            });
        }
        if model_text_differs {
            action_labels.push(model_view_label);
        }
        if !showing_model_text {
            action_labels.push(plain_toggle_label);
        }
        let actions_width = bubble_header_actions_width(ui, &action_labels);
        show_bubble_header_with_actions(
            ui,
            actions_width,
            any_action_visible,
            |ui| {
                ui.label(RichText::new(label).strong().color(style.label));
                if let Some(tokens) = estimated_text_tokens {
                    let mut metric = format!("≈{} text tokens", format_token_count(tokens));
                    if let Some(rate) = token_rate {
                        metric.push_str(" · ");
                        metric.push_str(&rate.format_rate());
                    }
                    let tooltip = token_metrics_tooltip(label, token_rate, streaming);
                    ui.weak(metric).on_hover_text(tooltip);
                }
                if local_only {
                    ui.weak("· Local only")
                        .on_hover_text("Shown in this transcript only; not sent to Ollama.");
                } else if label == "Tool" && model_text.is_some() {
                    if model_text_differs {
                        ui.weak("· Truncated for model").on_hover_text(
                            "Ollama received a shortened copy to fit the context allowance. Use \"Sent to model\" to inspect it.",
                        );
                    } else {
                        ui.weak("· Sent to model").on_hover_text(
                            "This exact text was sent to Ollama as the tool message.",
                        );
                    }
                }
            },
            |ui| {
                ui.set_min_height(24.0);
                if ui
                    .add_visible(
                        hovered || show_paired_copy || showing_model_text,
                        Button::new("Copy").frame_when_inactive(false),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(copy_body(showing_model_text));
                }
                if let Some(command) = preceding_command
                    && ui
                        .add(Button::new("Copy with command").frame_when_inactive(false))
                        .clicked()
                {
                    ui.ctx()
                        .copy_text(format!("{command}\n\n{}", copy_body(showing_model_text)));
                } else if let Some(error) = paired_error
                    && ui
                        .add(Button::new("Copy with error").frame_when_inactive(false))
                        .clicked()
                {
                    ui.ctx()
                        .copy_text(format!("{text}\n\n{}", plain_message_text(error)));
                }
                if model_text_differs
                    && ui
                        .add(Button::new(model_view_label).frame_when_inactive(false))
                        .clicked()
                {
                    showing_model_text = !showing_model_text;
                    ui.data_mut(|data| data.insert_temp(model_view_id, showing_model_text));
                }
                if !showing_model_text
                    && ui
                        .add_visible(
                            hovered,
                            Button::new(plain_toggle_label).frame_when_inactive(false),
                        )
                        .clicked()
                {
                    plain = !plain;
                    ui.data_mut(|data| data.insert_temp(plain_id, plain));
                }
            },
        );
        if showing_model_text && let Some(sent) = model_text {
            ui.add(Label::new(sent).wrap().selectable(true));
        } else if plain {
            ui.add(Label::new(plain_message_text(text)).wrap().selectable(true));
        } else if let Some(report) = diagnostic {
            // Match notebook cell error formatting: the diagnostic palette is designed for a dark background.
            Frame::new()
                .fill(Color32::from_gray(30))
                .corner_radius(4)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(320.0)
                        // A bubble can start below the outer viewport. Reserve room
                        // for its scroll area even when available height is zero.
                        .min_scrolled_height(320.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(
                                Label::new(DiagnosticReportView::new(report).layout_job())
                                    .selectable(true)
                                    .wrap(),
                            );
                        });
                });
        } else if label == "Tool command" {
            AgentChatTerminalStyle::show_command(ui, text);
        } else if matches!(label, "Tool" | "Error") {
            show_terminal_text(ui, text);
        } else {
            show_markdown(ui, text);
        }
        if let Some(logs) = tool_logs {
            logs.show(ui);
        }
        if !thumbnails.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (index, thumbnail) in thumbnails.iter().enumerate() {
                    show_thumbnail(ui, index, thumbnail);
                }
            });
        }
    });
    ui.data_mut(|data| data.insert_temp(rect_id, bubble_rect));
}

fn token_metrics_tooltip(
    label: &str,
    token_rate: Option<AgentChatTokenRate>,
    streaming: bool,
) -> String {
    let base = match label {
        "Tool" => "Estimate for the tool reply sent to Ollama.",
        "Tool command" => "Estimate for the tool command string requested by Ollama.",
        "Assistant" => "Estimate for the assistant text.",
        _ => "Estimate for submitted text. Images and chat formatting are excluded.",
    };
    let Some(rate) = token_rate else {
        return base.to_owned();
    };
    let detail = match label {
        "You" => rate.format_detail("Typed", Some("from first input to send")),
        "Tool" => rate.format_detail("Handled", None),
        "Tool command" => rate.format_detail("Ollama generated", None),
        "Assistant" if streaming => rate.format_detail("Streamed", Some("so far")),
        "Assistant" if rate.exact_tokens() => rate.format_detail("Ollama generated", None),
        "Assistant" => rate.format_detail("Generated", None),
        _ => rate.format_detail("Measured", None),
    };
    format!("{base}\n{detail}")
}

#[allow(
    clippy::too_many_arguments,
    reason = "Bubble sizing uses the message content and lane constraints directly without a parameter bag."
)]
fn preferred_bubble_width(
    ui: &Ui,
    label: &str,
    text: &str,
    has_diagnostic: bool,
    thumbnails: &[TextureHandle],
    estimated_text_tokens: Option<u64>,
    token_rate: Option<AgentChatTokenRate>,
    width_fraction: f32,
    width_cap: f32,
    streaming: bool,
    stroke_width: f32,
) -> f32 {
    let available = ui.available_width().max(1.0);
    let max_width = (available * width_fraction)
        .min(width_cap)
        .max(available.min(260.0))
        .min(available);
    if streaming
        || has_diagnostic
        || !thumbnails.is_empty()
        || matches!(label, "Tool command" | "Error")
    {
        return max_width;
    }
    let plain = plain_message_text(&text.replace("\r\n", "\n"));
    let lines: Vec<&str> = plain.lines().collect();
    if lines.len() > 4 || plain.contains("```") || plain.contains('|') {
        return max_width;
    }
    let min_width = if token_rate.is_some() {
        360.0_f32
    } else if estimated_text_tokens.is_some() {
        290.0_f32
    } else {
        220.0_f32
    }
    .min(max_width);
    let body_font = TextStyle::Body.resolve(ui.style());
    let longest_line = lines
        .into_iter()
        .max_by_key(|line| line.len())
        .unwrap_or_default();
    let measured = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(longest_line.to_owned(), body_font, Color32::TRANSPARENT)
            .size()
            .x
    });
    let horizontal_chrome =
        f32::from(BUBBLE_MARGIN.left + BUBBLE_MARGIN.right) + 20.0 + 2.0 * stroke_width;
    (measured + horizontal_chrome).clamp(min_width, max_width)
}

fn show_aligned_bubble<R>(
    ui: &mut Ui,
    alignment: Align,
    bubble_width: f32,
    style: AgentChatBubbleStyle,
    content: impl FnOnce(&mut Ui) -> R,
) -> (Rect, R) {
    let available = ui.available_width().max(1.0);
    let width = bubble_width.min(available).max(1.0);
    let gutter = match alignment {
        Align::Min => 0.0,
        Align::Center => ((available - width) * 0.5).max(0.0),
        Align::Max => (available - width).max(0.0),
    };
    let frame = Frame::new()
        .fill(style.fill)
        .stroke(style.stroke)
        .corner_radius(style.corner_radius)
        .inner_margin(BUBBLE_MARGIN);
    let inner_width = (width - frame.total_margin().sum().x).max(1.0);
    let draw_bubble = |ui: &mut Ui| {
        let response = frame.show(ui, |ui| {
            ui.set_width(inner_width);
            ui.set_max_width(inner_width);
            ui.with_layout(Layout::top_down(Align::Min), content).inner
        });
        (response.response.rect, response.inner)
    };
    if gutter > 0.0 {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(gutter);
            ui.allocate_ui_with_layout(
                Vec2::new(width, 0.0),
                Layout::top_down(Align::Min),
                draw_bubble,
            )
            .inner
        })
        .inner
    } else {
        ui.allocate_ui_with_layout(
            Vec2::new(width, 0.0),
            Layout::top_down(Align::Min),
            draw_bubble,
        )
        .inner
    }
}
