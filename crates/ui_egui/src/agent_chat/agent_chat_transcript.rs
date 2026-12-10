use super::agent_chat_composer::show_thumbnail;
use super::agent_chat_entry::AgentChatEntry;
use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_message_body::show_markdown;
use super::agent_chat_message_body::show_terminal_text;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_thread::AgentChatThread;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::agent_chat_transcript_mode::AgentChatTranscriptMode;
use crate::format_token_count::format_token_count;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_shell::ShellShapeType;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eyre::Result;
use teamy_cancellation::CancellationScope;

pub(super) fn conversation_text(
    thread: &AgentChatThread,
    mode: AgentChatTranscriptMode,
    scope: &CancellationScope,
) -> Result<String> {
    let mut transcript = String::new();
    for entry in &thread.entries {
        scope.bail_if_cancelled()?;
        append_heading(&mut transcript, entry.label);
        if let Some(review) = &entry.pipeline_review {
            review.write_transcript(&mut transcript);
            transcript.truncate(transcript.trim_end_matches('\n').len());
        } else if let Some(result) = &entry.tool_result {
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
        } else {
            transcript.push_str(&plain_message_text(&entry.text));
        }
    }
    if !thread.preview.is_empty() {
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

pub(super) fn show_entry(
    ui: &mut Ui,
    entry: &mut AgentChatEntry,
    scope: &CancellationScope,
    navigation: &mut Option<PortalTabOpen>,
) -> Option<AgentChatTranscriptAction> {
    if let Some(review) = &mut entry.pipeline_review {
        return review.show(ui, &entry.text);
    }
    if let Some(result) = &entry.tool_result {
        result.show(ui, scope, navigation);
    } else {
        show_message(
            ui,
            entry.label,
            &entry.text,
            &entry.thumbnails,
            entry.estimated_text_tokens,
        );
    }
    None
}

pub(super) fn show_message(
    ui: &mut Ui,
    label: &str,
    text: &str,
    thumbnails: &[TextureHandle],
    estimated_text_tokens: Option<u64>,
) {
    let rect_id = ui.make_persistent_id("message-rect");
    let plain_id = ui.make_persistent_id("plain-message");
    let hovered = ui
        .data(|data| data.get_temp::<Rect>(rect_id))
        .is_some_and(|rect| ui.rect_contains_pointer(rect));
    let mut plain = ui
        .data(|data| data.get_temp::<bool>(plain_id))
        .unwrap_or_default();
    let response = ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let heading = RichText::new(label).strong();
            ui.label(match label {
                "You" => heading.color(Color32::from_rgb(0, 94, 162)),
                "Tool" | "Tool command" => heading.color(Color32::from_rgb(121, 77, 0)),
                "Error" => heading.color(ui.visuals().error_fg_color),
                _ => heading,
            });
            if let Some(tokens) = estimated_text_tokens {
                let tooltip = if label == "Tool" {
                    "Estimate for the tool reply given to Ollama."
                } else {
                    "Estimate for submitted text. Images and chat formatting are excluded."
                };
                ui.weak(format!("≈{} text tokens", format_token_count(tokens)))
                    .on_hover_text(tooltip);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.set_min_height(24.0);
                if ui
                    .add_visible(hovered, Button::new("Copy").frame_when_inactive(false))
                    .clicked()
                {
                    ui.ctx().copy_text(plain_message_text(text));
                }
                let formatted_label = if matches!(label, "Tool" | "Tool command" | "Error") {
                    "Formatted"
                } else {
                    "Markdown"
                };
                if ui
                    .add_visible(
                        hovered,
                        Button::new(if plain { formatted_label } else { "Plain text" })
                            .frame_when_inactive(false),
                    )
                    .clicked()
                {
                    plain = !plain;
                    ui.data_mut(|data| data.insert_temp(plain_id, plain));
                }
            });
        });
        if plain {
            ui.add(Label::new(plain_message_text(text)).wrap().selectable(true));
        } else if label == "Tool command" {
            AgentChatTerminalStyle::show_command(ui, text);
        } else if matches!(label, "Tool" | "Error") {
            show_terminal_text(ui, text);
        } else {
            show_markdown(ui, text);
        }
        if !thumbnails.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (index, thumbnail) in thumbnails.iter().enumerate() {
                    show_thumbnail(ui, index, thumbnail);
                }
            });
        }
    });
    ui.data_mut(|data| data.insert_temp(rect_id, response.response.rect));
}
