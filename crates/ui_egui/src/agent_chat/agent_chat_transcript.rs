use super::agent_chat_bubble_action::AgentChatBubbleAction;
use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_bubble_role::AgentChatBubbleRole;
use super::agent_chat_bubble_style::AgentChatBubbleStyle;
use super::agent_chat_composer::show_thumbnail;
use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_message_body::show_copyable_layout;
use super::agent_chat_message_body::show_markdown;
use super::agent_chat_message_body::show_terminal_text;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_logs::AgentChatToolLogs;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::format_token_count::format_token_count;
use crate::inheritance::Inheritance;
use crate::portal_tab_id::PortalTabId;
use crate::portal_theme_ui::show_appearance_menu_links;
use crate::portal_theme_ui::show_bubble_color_submenu;
use crate::portal_window_id::PortalWindowId;
use crate::response_tooltip::ResponseTooltip;
use crate::ui_action_id::UiActionId;
use crate::ui_action_surface::UiActionSurface;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use crate::ui_appearance_scope::UiAppearanceScope;
use crate::ui_element_visibility::UiElementVisibility;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Popup;
use eframe::egui::PopupCloseBehavior;
use eframe::egui::Rect;
use eframe::egui::Response;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::TextStyle;
use eframe::egui::TextureHandle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

const BUBBLE_MARGIN: Margin = Margin::symmetric(12, 9);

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

    let appearance = UiAppearancePreferences::load(ui.ctx());
    let strings = appearance.strings(PortalWindowId::ROOT, None);
    let show_tokens = appearance
        .effective_visibility(UiActionId::ChatTokenBadge, PortalWindowId::ROOT, None, None)
        .is_inline(true);

    let (bubble_response, ()) =
        show_aligned_bubble(ui, Align::Center, width, palette.system, |ui| {
            let mut action_labels = vec![strings.copy];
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
                        RichText::new(strings.system_prompt_heading)
                            .strong()
                            .color(palette.system.label),
                    );
                    if show_tokens {
                        ui.weak(strings.text_tokens_estimate(&format_token_count(tokens), tokens))
                            .tooltip_above(
                                "Estimate for the system prompt text sent for this thread.",
                            );
                    }
                },
                |ui| {
                    if ui
                        .add(Button::new(strings.copy).frame_when_inactive(false))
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
                    .tooltip_above("Click to show the full system prompt");
                if response.clicked() {
                    ui.data_mut(|data| data.insert_temp(expanded_id, true));
                }
            }
        });
    let _ = bubble_response;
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
    let _ = show_message_with_actions(
        ui,
        label,
        text,
        None,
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
        false,
        PortalWindowId::ROOT,
        None,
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
    call: Option<&cloud_terrastodon_shell::agent_chat::ChatToolCall>,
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
    let _ = show_message_with_actions(
        ui,
        label,
        text,
        model_text,
        call,
        diagnostic,
        tool_logs,
        thumbnails,
        estimated_text_tokens,
        token_rate,
        preceding_command,
        paired_error,
        palette,
        streaming,
        false,
        PortalWindowId::ROOT,
        None,
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "Bubble rendering receives explicit message fields, scope identifiers, and resend capability without a parameter bag."
)]
pub(super) fn show_message_with_actions(
    ui: &mut Ui,
    label: &str,
    text: &str,
    model_text: Option<&str>,
    call: Option<&cloud_terrastodon_shell::agent_chat::ChatToolCall>,
    diagnostic: Option<&DiagnosticReport>,
    tool_logs: Option<&mut AgentChatToolLogs>,
    thumbnails: &[TextureHandle],
    estimated_text_tokens: Option<u64>,
    token_rate: Option<AgentChatTokenRate>,
    preceding_command: Option<&str>,
    paired_error: Option<&str>,
    palette: &AgentChatBubblePalette,
    streaming: bool,
    can_resend: bool,
    window_id: PortalWindowId,
    tab_id: Option<PortalTabId>,
) -> Option<AgentChatBubbleAction> {
    let rect_id = ui.make_persistent_id("message-rect");
    let plain_id = ui.make_persistent_id("plain-message");
    let model_view_id = ui.make_persistent_id("model-sent-message");
    let hovered = ui
        .data(|data| data.get_temp::<Rect>(rect_id))
        .is_some_and(|rect| ui.rect_contains_pointer(rect));
    let mut plain = ui
        .data(|data| data.get_temp::<bool>(plain_id))
        .unwrap_or_default();
    let model_text_differs =
        model_text.is_some_and(|sent| sent != text && sent != plain_message_text(text));
    let mut showing_model_text = model_text_differs
        && ui
            .data(|data| data.get_temp::<bool>(model_view_id))
            .unwrap_or_default();
    let local_only =
        matches!(label, "Error" | "Stopped") || (label == "Tool" && model_text.is_none());

    let appearance = UiAppearancePreferences::load(ui.ctx());
    let strings = appearance.strings(window_id, tab_id);
    let vis = |action: UiActionId| appearance.effective_visibility(action, window_id, tab_id, None);
    let copy_vis = vis(UiActionId::ChatCopy);
    let copy_paired_vis = vis(UiActionId::ChatCopyPaired);
    let plain_vis = vis(UiActionId::ChatPlainToggle);
    let model_text_vis = vis(UiActionId::ChatModelTextToggle);
    let token_badge_vis = vis(UiActionId::ChatTokenBadge);
    let resend_vis = vis(UiActionId::ChatResend);
    let edit_resend_vis = vis(UiActionId::ChatEditAndResend);

    let role = AgentChatBubbleRole::from_label(label);
    let (alignment, style, width_fraction, width_cap) = match label {
        "You" => (Align::Max, palette.user, 0.78, 740.0),
        "Tool" | "Tool command" => (Align::Min, palette.tool, 0.88, 880.0),
        "Stopped" => (Align::Center, palette.system, 0.72, 560.0),
        "Error" => (Align::Min, palette.error, 0.84, 820.0),
        _ => (Align::Min, palette.agent, 0.84, 820.0),
    };
    let display_sender = match label {
        "You" => strings.you_sender,
        "Assistant" => strings.assistant_sender,
        "Tool" => strings.tool_sender,
        "Tool command" => strings.tool_command_sender,
        "Error" => strings.error_sender,
        "Stopped" => strings.stopped_sender,
        other => other,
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

    let copy_body = |use_model_text: bool| {
        if use_model_text && let Some(sent) = model_text {
            sent.to_owned()
        } else {
            plain_message_text(text)
        }
    };
    let show_paired_copy = preceding_command.is_some() || paired_error.is_some();
    let formatted_label = if matches!(label, "Tool" | "Tool command" | "Error") {
        strings.formatted
    } else {
        strings.markdown
    };
    let model_view_label = if showing_model_text {
        strings.full_view
    } else {
        strings.sent_to_model
    };
    let plain_toggle_label = if plain {
        formatted_label
    } else {
        strings.plain_text
    };
    let paired_copy_label = if preceding_command.is_some() {
        strings.copy_with_command
    } else {
        strings.copy_with_error
    };

    let inline_copy = copy_vis.is_inline(hovered)
        || (copy_vis != UiElementVisibility::Hidden
            && copy_vis != UiElementVisibility::MenuOnly
            && (show_paired_copy || showing_model_text));
    let inline_paired = show_paired_copy && copy_paired_vis.is_inline(hovered);
    let inline_model = model_text_differs && model_text_vis.is_inline(hovered);
    let inline_plain = !showing_model_text && plain_vis.is_inline(hovered);
    let inline_resend = can_resend && resend_vis.is_inline(hovered);
    let inline_edit_resend = can_resend && edit_resend_vis.is_inline(hovered);
    let any_action_visible = inline_copy
        || inline_paired
        || inline_model
        || inline_plain
        || inline_resend
        || inline_edit_resend;

    let mut triggered_action: Option<AgentChatBubbleAction> = None;
    let mut text_context_menu = false;

    let (bubble_response, ()) = show_aligned_bubble(ui, alignment, bubble_width, style, |ui| {
        let mut action_labels = Vec::new();
        if copy_vis != UiElementVisibility::Hidden && copy_vis != UiElementVisibility::MenuOnly {
            action_labels.push(strings.copy);
        }
        if show_paired_copy
            && copy_paired_vis != UiElementVisibility::Hidden
            && copy_paired_vis != UiElementVisibility::MenuOnly
        {
            action_labels.push(paired_copy_label);
        }
        if model_text_differs
            && model_text_vis != UiElementVisibility::Hidden
            && model_text_vis != UiElementVisibility::MenuOnly
        {
            action_labels.push(model_view_label);
        }
        if !showing_model_text
            && plain_vis != UiElementVisibility::Hidden
            && plain_vis != UiElementVisibility::MenuOnly
        {
            action_labels.push(plain_toggle_label);
        }
        if can_resend
            && resend_vis != UiElementVisibility::Hidden
            && resend_vis != UiElementVisibility::MenuOnly
        {
            action_labels.push(strings.resend);
        }
        if can_resend
            && edit_resend_vis != UiElementVisibility::Hidden
            && edit_resend_vis != UiElementVisibility::MenuOnly
        {
            action_labels.push(strings.edit_and_resend);
        }
        let actions_width = bubble_header_actions_width(ui, &action_labels);
        show_bubble_header_with_actions(
            ui,
            actions_width,
            any_action_visible,
            |ui| {
                ui.label(RichText::new(display_sender).strong().color(style.label));
                if let Some(tokens) = estimated_text_tokens
                    && token_badge_vis.is_inline(hovered)
                {
                    let mut metric =
                        strings.text_tokens_estimate(&format_token_count(tokens), tokens);
                    if let Some(rate) = token_rate {
                        metric.push_str(" · ");
                        metric.push_str(&rate.format_rate());
                    }
                    let tooltip = token_metrics_tooltip(label, token_rate, streaming);
                    ui.weak(metric).tooltip_above(tooltip);
                }
                if local_only {
                    ui.weak(strings.local_only)
                        .tooltip_above("Shown in this transcript only; not sent to Ollama.");
                } else if label == "Tool"
                    && let Some(sent) = model_text
                {
                    let status =
                        super::agent_chat_tool_result_status::AgentChatToolResultStatus::disclosure(
                            call,
                            sent,
                            call.and_then(|c| c.local_text())
                                .map_or(model_text_differs, |local| local != sent),
                        );
                    ui.weak(status.label()).tooltip_above(status.tooltip());
                }
            },
            |ui| {
                ui.set_min_height(24.0);
                if copy_vis != UiElementVisibility::Hidden
                    && copy_vis != UiElementVisibility::MenuOnly
                    && ui
                        .add_visible(
                            inline_copy,
                            Button::new(strings.copy).frame_when_inactive(false),
                        )
                        .clicked()
                {
                    ui.ctx().copy_text(copy_body(showing_model_text));
                }
                if inline_paired {
                    if let Some(command) = preceding_command
                        && ui
                            .add(Button::new(strings.copy_with_command).frame_when_inactive(false))
                            .clicked()
                    {
                        ui.ctx()
                            .copy_text(format!("{command}\n\n{}", copy_body(showing_model_text)));
                    } else if let Some(error) = paired_error
                        && ui
                            .add(Button::new(strings.copy_with_error).frame_when_inactive(false))
                            .clicked()
                    {
                        ui.ctx()
                            .copy_text(format!("{text}\n\n{}", plain_message_text(error)));
                    }
                }
                if inline_model
                    && ui
                        .add(Button::new(model_view_label).frame_when_inactive(false))
                        .clicked()
                {
                    showing_model_text = !showing_model_text;
                    ui.data_mut(|data| data.insert_temp(model_view_id, showing_model_text));
                }
                if !showing_model_text
                    && plain_vis != UiElementVisibility::Hidden
                    && plain_vis != UiElementVisibility::MenuOnly
                    && ui
                        .add_visible(
                            inline_plain,
                            Button::new(plain_toggle_label).frame_when_inactive(false),
                        )
                        .clicked()
                {
                    plain = !plain;
                    ui.data_mut(|data| data.insert_temp(plain_id, plain));
                }
                if can_resend
                    && resend_vis != UiElementVisibility::Hidden
                    && resend_vis != UiElementVisibility::MenuOnly
                    && ui
                        .add_visible(
                            inline_resend,
                            Button::new(strings.resend).frame_when_inactive(false),
                        )
                        .clicked()
                {
                    triggered_action = Some(AgentChatBubbleAction::Resend);
                }
                if can_resend
                    && edit_resend_vis != UiElementVisibility::Hidden
                    && edit_resend_vis != UiElementVisibility::MenuOnly
                    && ui
                        .add_visible(
                            inline_edit_resend,
                            Button::new(strings.edit_and_resend).frame_when_inactive(false),
                        )
                        .clicked()
                {
                    triggered_action = Some(AgentChatBubbleAction::EditAndResend);
                }
            },
        );
        let displayed = if showing_model_text {
            model_text.unwrap_or(text)
        } else {
            text
        };
        if label == "Tool" && diagnostic.is_none() && displayed.len() > 8192 {
            // Copy still uses the complete result, even for single-line JSON.
            let lines = tool_lines(displayed);
            ScrollArea::both()
                .max_height(320.)
                .auto_shrink([false, true])
                .show_rows(
                    ui,
                    ui.text_style_height(&eframe::egui::TextStyle::Monospace),
                    lines.len(),
                    |ui, range| {
                        for line in &lines[range] {
                            ui.add(
                                Label::new(RichText::new(plain_message_text(line)).monospace())
                                    .extend()
                                    .selectable(true),
                            );
                        }
                    },
                );
        } else if showing_model_text && let Some(sent) = model_text {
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
                            let response = show_copyable_layout(
                                ui,
                                DiagnosticReportView::new(report).layout_job(),
                            );
                            text_context_menu = response.secondary_clicked();
                        });
                });
        } else if label == "Tool command" {
            AgentChatTerminalStyle::show_command(ui, text);
        } else if matches!(label, "Tool" | "Error") {
            text_context_menu = show_terminal_text(ui, text).secondary_clicked();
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
    let bubble_rect = bubble_response.rect;
    ui.data_mut(|data| data.insert_temp(rect_id, bubble_rect));

    let open_menu = !text_context_menu
        && ui.rect_contains_pointer(bubble_rect)
        && ui.input(|input| input.pointer.secondary_clicked());
    Popup::menu(&bubble_response)
        .at_pointer_fixed()
        .open_memory(open_menu.then_some(true.into()))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.strong(strings.message_actions);
            if copy_vis.in_context_menu()
                && ui
                    .add(Button::new(strings.copy).frame_when_inactive(false))
                    .clicked()
            {
                ui.ctx().copy_text(copy_body(showing_model_text));
                ui.close();
            }
            if show_paired_copy && copy_paired_vis.in_context_menu() {
                if let Some(command) = preceding_command
                    && ui
                        .add(Button::new(strings.copy_with_command).frame_when_inactive(false))
                        .clicked()
                {
                    ui.ctx()
                        .copy_text(format!("{command}\n\n{}", copy_body(showing_model_text)));
                    ui.close();
                } else if let Some(error) = paired_error
                    && ui
                        .add(Button::new(strings.copy_with_error).frame_when_inactive(false))
                        .clicked()
                {
                    ui.ctx()
                        .copy_text(format!("{text}\n\n{}", plain_message_text(error)));
                    ui.close();
                }
            }
            if !showing_model_text
                && plain_vis.in_context_menu()
                && ui
                    .add(Button::new(plain_toggle_label).frame_when_inactive(false))
                    .clicked()
            {
                plain = !plain;
                ui.data_mut(|data| data.insert_temp(plain_id, plain));
                ui.close();
            }
            if model_text_differs
                && model_text_vis.in_context_menu()
                && ui
                    .add(Button::new(model_view_label).frame_when_inactive(false))
                    .clicked()
            {
                showing_model_text = !showing_model_text;
                ui.data_mut(|data| data.insert_temp(model_view_id, showing_model_text));
                ui.close();
            }
            if can_resend {
                if resend_vis.in_context_menu()
                    && ui
                        .add(Button::new(strings.resend).frame_when_inactive(false))
                        .clicked()
                {
                    triggered_action = Some(AgentChatBubbleAction::Resend);
                    ui.close();
                }
                if edit_resend_vis.in_context_menu()
                    && ui
                        .add(Button::new(strings.edit_and_resend).frame_when_inactive(false))
                        .clicked()
                {
                    triggered_action = Some(AgentChatBubbleAction::EditAndResend);
                    ui.close();
                }
            }
            ui.separator();
            show_bubble_color_submenu(ui, role, palette, strings);
            ui.menu_button(strings.customize_actions, |ui| {
                UiAppearancePreferences::edit(ui, |prefs, ui| {
                    let strings = prefs.strings(window_id, tab_id);
                    for descriptor in UiActionSurface::ChatMessageBubble.actions() {
                        let action = descriptor.id;
                        ui.menu_button(action.label(strings), |ui| {
                            let current =
                                prefs.effective_visibility(action, window_id, tab_id, None);
                            for mode in UiElementVisibility::ALL {
                                if ui
                                    .selectable_label(current == mode, mode.label(strings))
                                    .clicked()
                                {
                                    prefs.set_visibility(
                                        action,
                                        UiAppearanceScope::Global,
                                        Inheritance::Override(mode),
                                    );
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            });
            ui.separator();
            if let Some(open) = show_appearance_menu_links(ui, window_id, tab_id, true) {
                triggered_action = Some(AgentChatBubbleAction::Navigate(open));
            }
        });

    triggered_action
}

fn tool_lines(text: &str) -> Vec<&str> {
    let mut lines = vec![];
    for mut line in text.lines() {
        while line.len() > 1024 {
            let end = line.floor_char_boundary(1024);
            lines.push(&line[..end]);
            line = &line[end..];
        }
        lines.push(line);
    }
    lines
}

#[test]
fn long_tool_rows_do_not_split_unicode_or_skip_blank_lines() {
    let line = "💡".repeat(600);
    let text = format!("a{line}\n\nend");
    let rows = tool_lines(&text);
    assert_eq!(rows[..3].concat(), format!("a{line}"));
    assert_eq!(&rows[3..], &["", "end"]);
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
        || text.len() > 8192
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

pub(super) fn show_aligned_bubble<R>(
    ui: &mut Ui,
    alignment: Align,
    bubble_width: f32,
    style: AgentChatBubbleStyle,
    content: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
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
        (response.response, response.inner)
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

#[cfg(test)]
mod bubble_surface_tests {
    use super::*;
    use crate::locale::Locale;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use eframe::egui::Visuals;
    use eframe::egui::pos2;
    use eframe::egui::vec2;

    #[test]
    fn bubble_context_menu_exposes_resend_edit_and_theme_actions_and_respects_locale() {
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.0);
        let palette = AgentChatBubblePalette::from_user_accent(
            Color32::from_rgb(0, 120, 212),
            &Visuals::light(),
        );
        let run = |events| {
            let mut action = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(720.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = show_message_with_actions(
                        ui,
                        "You",
                        "list resource groups",
                        None,
                        None,
                        None,
                        None,
                        &[],
                        Some(4),
                        None,
                        None,
                        None,
                        &palette,
                        false,
                        true,
                        PortalWindowId::ROOT,
                        Some(PortalTabId(1)),
                    );
                },
            );
            output.textures_delta.clear();
            (output, action)
        };

        let (initial, _) = run(vec![]);
        let body_pos = initial
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "list resource groups" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("rendered user bubble text");

        let click = |pos: Pos2, button: PointerButton| {
            let event = |pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let _ = run(vec![Event::PointerMoved(pos), event(true)]);
            let (_, action) = run(vec![event(false)]);
            let (after, later_action) = run(vec![]);
            (after, action.or(later_action))
        };

        // Right-click bubble to open declarative context menu.
        let (menu_frame, _) = click(body_pos, PointerButton::Secondary);
        let labels: Vec<_> = menu_frame
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for expected in [
            "Resend",
            "Edit & Resend",
            "Customize bubble color",
            "Customize chat theme",
            "Change theme",
            "Language",
        ] {
            assert!(
                labels.iter().any(|text| text == expected),
                "missing menu item {expected:?} in {labels:?}"
            );
        }

        // Click "Edit & Resend" and verify typed action returns.
        let edit_pos = menu_frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "Edit & Resend" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("Edit & Resend button");
        let (_, action) = click(edit_pos, PointerButton::Primary);
        assert_eq!(action, Some(AgentChatBubbleAction::EditAndResend));

        // Switch tab locale to French and verify localized bubble chrome updates immediately.
        UiAppearancePreferences::mutate(&ctx, |prefs| {
            prefs.set_locale(
                UiAppearanceScope::Tab(PortalTabId(1)),
                Inheritance::Override(Locale::Fr),
            );
        });
        let (fr_frame, _) = run(vec![]);
        let fr_texts: Vec<_> = fr_frame
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            fr_texts.iter().any(|text| text == "Vous"),
            "expected French sender label 'Vous' in {fr_texts:?}"
        );
        assert!(
            fr_texts.iter().any(|text| text.contains("jetons texte")),
            "expected French token estimate in {fr_texts:?}"
        );
        let _ = pos2(0.0, 0.0);
    }
}
