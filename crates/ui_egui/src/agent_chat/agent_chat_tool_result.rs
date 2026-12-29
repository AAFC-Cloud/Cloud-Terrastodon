use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_output_buffer::AgentChatOutputBuffer;
use super::agent_chat_result_preview_format::AgentChatResultPreviewFormat;
use super::agent_chat_token_rate::AgentChatTokenRate;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use crate::format_token_count::format_token_count;
use crate::portal_tab_open::PortalTabOpen;
use crate::preview_resize_grip::show_preview_resize_grip;
use crate::reflected_output_table::ReflectedOutputTable;
use crate::reflected_value_tree::ReflectedValueTree;
use crate::resource_output::format_label;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::OutputPresentation;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eyre::Result;
use std::sync::Arc;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_tracing::gui::escape_display;

type Preview = Arc<Result<(String, Option<usize>)>>;

/// A tool's structured output with its thread-local reference and disclosure status.
pub(super) struct AgentChatToolResult {
    pub index: usize,
    pub output: CliOutput,
    pub status: AgentChatToolResultStatus,
    /// Exact string delivered to Ollama as the `role: "tool"` message content,
    /// once a sharing decision has been reached.
    pub model_text: Option<String>,
    pub estimated_response_tokens: Option<u64>,
    pub execution_duration: Option<Duration>,
}

impl AgentChatToolResult {
    const PREVIEW_BYTES: usize = 32 * 1024;
    const MIN_PREVIEW_HEIGHT: f32 = 120.0;
    const DEFAULT_PREVIEW_HEIGHT: f32 = 400.0;
    const APPROVAL_PREVIEW_HEIGHT: f32 = 260.0;

    pub(super) fn token_rate(&self) -> Option<AgentChatTokenRate> {
        let tokens = self.estimated_response_tokens?;
        let duration = self.execution_duration?;
        AgentChatTokenRate::from_estimated(tokens, duration)
    }

    pub(super) fn summary(&self) -> String {
        let label = self.status.label();
        let mut summary = match self.status {
            AgentChatToolResultStatus::TooLarge {
                allowance_tokens,
                actual_tokens,
                actual_tokens_capped,
                ..
            } => {
                let comparison = if actual_tokens_capped { ">" } else { "≈" };
                format!(
                    "Tool result #{} · {label} ({comparison}{} > {} tokens) · expand to view full output",
                    self.index,
                    format_token_count(actual_tokens),
                    format_token_count(allowance_tokens),
                )
            }
            _ => format!("Tool result #{} · {label}", self.index),
        };
        if let Some(tokens) = self.estimated_response_tokens {
            let kind = if matches!(
                self.status,
                AgentChatToolResultStatus::Shared | AgentChatToolResultStatus::Shortened
            ) {
                "text"
            } else {
                "notice"
            };
            summary.push_str(&format!(" · ≈{} {kind} tokens", format_token_count(tokens)));
            if let Some(rate) = self.token_rate() {
                summary.push_str(&format!(" · {}", rate.format_rate()));
            }
        }
        summary
    }

    pub(super) fn render_for_copy(&self, scope: &CancellationScope) -> Result<String> {
        let format = if matches!(
            self.output.presentation(),
            Some(OutputPresentation::Terminal(OutputFormat::Text))
        ) {
            OutputFormat::Text
        } else {
            OutputFormat::Json
        };
        match self.output.render(Some(format), false, scope)? {
            Some(rendered) if format == OutputFormat::Json => Ok(rendered),
            Some(rendered) => Ok(plain_message_text(&rendered)),
            None => Err(eyre::eyre!("This tool result has no output to copy")),
        }
    }

    pub(super) fn show(
        &self,
        ui: &mut Ui,
        preceding_command: Option<&str>,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
    ) {
        let response = CollapsingHeader::new(self.summary())
            .id_salt(("tool-result", self.index))
            .show(ui, |ui| {
                self.show_preview(ui, preceding_command, scope, true, navigation)
            });
        response
            .header_response
            .clone()
            .tooltip_above(self.status.tooltip());
        if let Some(rate) = self.token_rate() {
            let tooltip = rate.format_detail("Command produced", Some("of tool output"));
            response.header_response.tooltip_above(tooltip);
        }
    }

    pub(super) fn show_preview(
        &self,
        ui: &mut Ui,
        preceding_command: Option<&str>,
        scope: &CancellationScope,
        resizable: bool,
        navigation: &mut Option<PortalTabOpen>,
    ) {
        let picker_id = ui.make_persistent_id(("result-format", self.index));
        let value = self.output.peek_facet();
        let table = value.and_then(ReflectedOutputTable::new);
        let mut format = ui
            .data(|data| data.get_temp::<AgentChatResultPreviewFormat>(picker_id))
            .unwrap_or_else(|| match self.output.presentation() {
                Some(OutputPresentation::Terminal(format)) if format != OutputFormat::Auto => {
                    AgentChatResultPreviewFormat::Output(format)
                }
                Some(OutputPresentation::Tree) if value.is_some() => {
                    AgentChatResultPreviewFormat::Tree
                }
                _ if table.is_some() => AgentChatResultPreviewFormat::Table,
                Some(OutputPresentation::Rich) if value.is_some() => {
                    AgentChatResultPreviewFormat::Tree
                }
                _ => AgentChatResultPreviewFormat::Output(OutputFormat::Json),
            });
        if let AgentChatToolResultStatus::TooLarge {
            allowance_tokens,
            actual_tokens,
            actual_tokens_capped,
            runner_headroom_tokens,
        } = self.status
        {
            let comparison = if actual_tokens_capped { ">" } else { "≈" };
            Frame::NONE
                .fill(ui.visuals().warn_fg_color.gamma_multiply(0.12))
                .corner_radius(6)
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Withheld from model")
                            .strong()
                            .color(ui.visuals().warn_fg_color),
                    );
                    ui.label(format!(
                        "This output is {comparison}{} tokens, above the {}-token share limit (runner headroom {} tokens). The full local data is shown below; choose \"Sent to model\" to see the exact notice Ollama received.",
                        format_token_count(actual_tokens),
                        format_token_count(allowance_tokens),
                        format_token_count(runner_headroom_tokens),
                    ));
                });
            ui.add_space(4.0);
        }
        ui.horizontal_wrapped(|ui| {
            if self.model_text.is_some() {
                let choice = AgentChatResultPreviewFormat::ModelInput;
                ui.selectable_value(&mut format, choice, choice.label())
                    .tooltip_above("Exact text sent to Ollama as the tool message.");
            }
            if table.is_some() {
                let choice = AgentChatResultPreviewFormat::Table;
                ui.selectable_value(&mut format, choice, choice.label());
            }
            if value.is_some() {
                let choice = AgentChatResultPreviewFormat::Tree;
                ui.selectable_value(&mut format, choice, choice.label());
            }
            for output in [
                OutputFormat::Json,
                OutputFormat::FacetPretty,
                OutputFormat::Text,
            ] {
                let choice = AgentChatResultPreviewFormat::Output(output);
                ui.selectable_value(&mut format, choice, choice.label());
            }
        });
        if format != AgentChatResultPreviewFormat::ModelInput
            && self.model_text.is_some()
            && !matches!(
                self.status,
                AgentChatToolResultStatus::Shared
                    | AgentChatToolResultStatus::Shortened
                    | AgentChatToolResultStatus::TooLarge { .. }
            )
        {
            ui.weak(
                "Local preview only · Ollama received a short notice (choose \"Sent to model\" to inspect exact text).",
            );
        }
        ui.data_mut(|data| data.insert_temp(picker_id, format));
        if format == AgentChatResultPreviewFormat::ModelInput
            && let Some(sent) = &self.model_text
        {
            let resize_id = resizable.then(|| picker_id.with("preview-height"));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(Button::new("Copy sent text").frame_when_inactive(false))
                    .clicked()
                {
                    ui.ctx().copy_text(sent.clone());
                }
                if let Some(command) = preceding_command
                    && ui
                        .add(Button::new("Copy with command").frame_when_inactive(false))
                        .clicked()
                {
                    ui.ctx().copy_text(format!("{command}\n\n{sent}"));
                }
            });
            Self::show_output(ui, picker_id.with("model-input"), resize_id, sent);
            return;
        }
        Self::show_cli_output_in_format(
            ui,
            &self.output,
            picker_id,
            format,
            preceding_command,
            scope,
            resizable,
            navigation,
        );
    }

    /// Render any [`CliOutput`] using the shared preview viewer (`Rich`/`Table`, `Tree`, `JSON`, `Facet Pretty`, `Text`).
    #[allow(
        clippy::too_many_arguments,
        reason = "Shared output preview renders an explicit CliOutput with format, scope, and optional command copy pairing."
    )]
    pub(super) fn show_cli_output_in_format(
        ui: &mut Ui,
        output: &CliOutput,
        picker_id: Id,
        format: AgentChatResultPreviewFormat,
        preceding_command: Option<&str>,
        scope: &CancellationScope,
        resizable: bool,
        navigation: &mut Option<PortalTabOpen>,
    ) {
        let value = output.peek_facet();
        let table = value.and_then(ReflectedOutputTable::new);
        let resize_id = resizable.then(|| picker_id.with("preview-height"));

        let format = match (format, value) {
            (
                AgentChatResultPreviewFormat::Table | AgentChatResultPreviewFormat::Tree,
                Some(value),
            ) => {
                let (height, max_height) = Self::preview_height(ui, resize_id);
                if format == AgentChatResultPreviewFormat::Table
                    && let Some(table) = table
                {
                    if let Some(target) = table.show(ui, picker_id.with("table"), height) {
                        *navigation = Some(target);
                    }
                } else {
                    *navigation = ReflectedValueTree::show_preview(
                        ui,
                        value,
                        ScrollArea::both()
                            .id_salt(picker_id.with("tree"))
                            .max_height(height)
                            .auto_shrink([false, !resizable]),
                        false,
                    )
                    .or(navigation.take());
                }
                if let Some(id) = resize_id {
                    show_preview_resize_grip(
                        ui,
                        id,
                        "grip",
                        height,
                        Self::MIN_PREVIEW_HEIGHT..=max_height,
                        "Drag to resize tool output",
                    );
                }
                return;
            }
            (AgentChatResultPreviewFormat::Output(format), _) => format,
            _ => OutputFormat::Json,
        };

        let preview_id = picker_id.with(format_label(format));
        let page_id = preview_id.with("pages");
        let mut offsets = ui.data(|data| data.get_temp::<Vec<usize>>(page_id));
        let page = offsets.as_ref().map_or(1, |offsets| offsets.len() + 1);
        let offset = offsets
            .as_ref()
            .and_then(|offsets| offsets.last())
            .copied()
            .unwrap_or_default();
        let preview = ui
            .data(|data| data.get_temp::<(usize, Preview)>(preview_id))
            .filter(|(cached_offset, _)| *cached_offset == offset)
            .map(|(_, preview)| preview);
        let preview = preview.unwrap_or_else(|| {
            let preview = Arc::new(Self::render_output_preview(output, format, offset, scope));
            if !scope.is_cancelled() {
                ui.data_mut(|data| data.insert_temp(preview_id, (offset, Arc::clone(&preview))));
            }
            preview
        });
        match preview.as_ref() {
            Ok((text, next_offset)) => {
                let paginated = page > 1 || next_offset.is_some();
                ui.horizontal_wrapped(|ui| {
                    if page > 1
                        && ui
                            .add(Button::new("Previous").frame_when_inactive(false))
                            .clicked()
                    {
                        if let Some(offsets) = offsets.as_mut() {
                            offsets.pop();
                        }
                        ui.ctx().request_repaint();
                    }
                    if paginated {
                        ui.weak(format!("Page {page}"));
                    }
                    if let Some(next_offset) = next_offset
                        && ui
                            .add(Button::new("Next").frame_when_inactive(false))
                            .clicked()
                    {
                        offsets.get_or_insert_with(Vec::new).push(*next_offset);
                        ui.ctx().request_repaint();
                    }
                    let copy_label = if paginated {
                        "Copy page"
                    } else {
                        "Copy output"
                    };
                    if ui
                        .add(Button::new(copy_label).frame_when_inactive(false))
                        .clicked()
                    {
                        ui.ctx().copy_text(text.clone());
                    }
                    let error_id = preview_id.with("copy-error");
                    let full = paginated
                        && ui
                            .add(Button::new("Copy full output").frame_when_inactive(false))
                            .clicked();
                    let paired = preceding_command.filter(|_| {
                        ui.add(Button::new("Copy with command").frame_when_inactive(false))
                            .clicked()
                    });
                    if full || paired.is_some() {
                        let result = if paginated {
                            output
                                .render(Some(format), false, scope)
                                .and_then(|value| {
                                    value.ok_or_else(|| eyre::eyre!("No output available"))
                                })
                                .map(|value| {
                                    if format == OutputFormat::Json {
                                        value
                                    } else {
                                        plain_message_text(&value)
                                    }
                                })
                        } else {
                            Ok(text.clone())
                        };
                        match result {
                            Ok(value) => {
                                ui.data_mut(|d| d.remove::<String>(error_id));
                                ui.ctx().copy_text(if let Some(command) = paired {
                                    format!("{command}\n\n{value}")
                                } else {
                                    value
                                });
                            }
                            Err(error) => ui.data_mut(|d| {
                                d.insert_temp(
                                    error_id,
                                    format!("Could not render the full output · {error}"),
                                );
                            }),
                        }
                    }
                    if let Some(message) = ui.data(|d| d.get_temp::<String>(error_id)) {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                        if ui.small_button("Dismiss").clicked() {
                            ui.data_mut(|d| d.remove::<String>(error_id));
                        }
                    }
                });
                if let Some(offsets) = offsets {
                    ui.data_mut(|data| data.insert_temp(page_id, offsets));
                }
                Self::show_output(ui, preview_id.with(offset), resize_id, text);
            }
            Err(error) => {
                ui.weak(format!("Could not render the preview · {error}"));
            }
        }
    }

    fn preview_height(ui: &Ui, resize_id: Option<Id>) -> (f32, f32) {
        let manual_height = resize_id.and_then(|id| ui.data(|data| data.get_temp::<f32>(id)));
        let max_height = ui
            .ctx()
            .content_rect()
            .height()
            .max(Self::MIN_PREVIEW_HEIGHT);
        let height = if resize_id.is_some() {
            manual_height
                .unwrap_or(Self::DEFAULT_PREVIEW_HEIGHT)
                .min(max_height)
        } else {
            Self::APPROVAL_PREVIEW_HEIGHT
        };
        (height, max_height)
    }

    fn show_output(ui: &mut Ui, scroll_id: Id, resize_id: Option<Id>, text: &str) {
        let manually_resized =
            resize_id.is_some_and(|id| ui.data(|data| data.get_temp::<f32>(id)).is_some());
        let (height, max_height) = Self::preview_height(ui, resize_id);
        let mut scroll_area = ScrollArea::both()
            .id_salt(scroll_id)
            .max_height(height)
            .auto_shrink([false, !manually_resized]);
        if resize_id.is_some() {
            // The transcript can scroll to fit a preview past its visible bottom.
            scroll_area = scroll_area.min_scrolled_height(height);
        }
        let preview = scroll_area.show(ui, |ui| {
            ui.add(
                Label::new(RichText::new(escape_display(text)).monospace())
                    .selectable(true)
                    .wrap_mode(TextWrapMode::Extend),
            );
        });

        if let Some(id) = resize_id
            && (manually_resized || preview.content_size.y > preview.inner_rect.height())
        {
            show_preview_resize_grip(
                ui,
                id,
                "grip",
                height,
                Self::MIN_PREVIEW_HEIGHT..=max_height,
                "Drag to resize tool output",
            );
        }
    }

    #[cfg(test)]
    fn render_preview(
        &self,
        format: OutputFormat,
        offset: usize,
        scope: &CancellationScope,
    ) -> Result<(String, Option<usize>)> {
        Self::render_output_preview(&self.output, format, offset, scope)
    }

    fn render_output_preview(
        output: &CliOutput,
        format: OutputFormat,
        offset: usize,
        scope: &CancellationScope,
    ) -> Result<(String, Option<usize>)> {
        let mut buffer = AgentChatOutputBuffer::window(offset, Self::PREVIEW_BYTES);
        let rendered = output
            .clone_value()
            .write_to(Some(format), false, &mut buffer, scope);
        let has_more = buffer.exceeded();
        if !has_more || scope.is_cancelled() {
            rendered?;
        }
        let mut bytes = buffer.into_bytes();
        // End before a partial code point so the next page begins with the
        // complete character. Other UTF-8 errors still fail the preview.
        if has_more
            && let Err(error) = std::str::from_utf8(&bytes)
            && error.error_len().is_none()
        {
            bytes.truncate(error.valid_up_to());
        }
        let next_offset = has_more.then(|| offset + bytes.len());
        let mut text = String::from_utf8(bytes)?;
        if format != OutputFormat::Json {
            text = plain_message_text(&text);
        }
        Ok((text, next_offset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_azure::AzureResourceGroup;
    use eframe::egui::Context;
    use eframe::egui::CursorIcon;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Vec2;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn oversized_resource_group_results_default_to_a_table_and_keep_json_available() -> Result<()> {
        let group = AzureResourceGroup {
            id: "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/example"
                .parse()?,
            subscription_name: "Example subscription".parse()?,
            tenant_id: "00000000-0000-0000-0000-000000000002".parse()?,
            location: "canadacentral".parse()?,
            managed_by: None,
            name: "example".parse()?,
            properties: Default::default(),
            tags: Default::default(),
        };
        let result = AgentChatToolResult {
            index: 0,
            output: CliOutput::facet(Arc::new(vec![Arc::new(group)])),
            status: AgentChatToolResultStatus::TooLarge {
                allowance_tokens: 0,
                actual_tokens: 0,
                actual_tokens_capped: false,
                runner_headroom_tokens: 0,
            },
            model_text: Some("The command succeeded. Tool result #0 was withheld.".to_owned()),
            estimated_response_tokens: None,
            execution_duration: None,
        };
        let context = Context::default();
        CancellationToken::new().with_scope(|scope| {
            let frame = |format| {
                let mut shown = None;
                let mut output = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 640.0))),
                        ..Default::default()
                    },
                    |ui| {
                        let picker_id = ui.make_persistent_id(("result-format", result.index));
                        if let Some(format) = format {
                            ui.data_mut(|data| data.insert_temp(picker_id, format));
                        }
                        result.show_preview(ui, None, &scope, true, &mut None);
                        shown = ui.data(|data| data.get_temp(picker_id));
                    },
                );
                output.textures_delta.clear();
                shown
            };
            assert_eq!(frame(None), Some(AgentChatResultPreviewFormat::Table),);
            let json = Some(AgentChatResultPreviewFormat::Output(OutputFormat::Json));
            assert_eq!(frame(json), json);
            Ok(())
        })
    }

    #[test]
    fn too_large_results_keep_full_local_output_visible_and_summarize_withholding() -> Result<()> {
        let result = AgentChatToolResult {
            index: 4,
            output: CliOutput::facet(vec!["first row".to_owned(), "last row marker".to_owned()]),
            status: AgentChatToolResultStatus::TooLarge {
                allowance_tokens: 100,
                actual_tokens: 250,
                actual_tokens_capped: false,
                runner_headroom_tokens: 5_000,
            },
            model_text: Some(
                "The command succeeded. Tool result #4 was withheld from the model.".to_owned(),
            ),
            estimated_response_tokens: Some(30),
            execution_duration: None,
        };
        let summary = result.summary();
        assert!(
            summary.contains("Withheld for size (notice only)"),
            "{summary}"
        );
        assert!(summary.contains("≈250 > 100 tokens"), "{summary}");

        let context = Context::default();
        CancellationToken::new().with_scope(|scope| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(960.0, 640.0))),
                    ..Default::default()
                },
                |ui| {
                    let picker_id = ui.make_persistent_id(("result-format", result.index));
                    ui.data_mut(|data| {
                        data.insert_temp(
                            picker_id,
                            AgentChatResultPreviewFormat::Output(OutputFormat::Text),
                        );
                    });
                    result.show_preview(ui, None, &scope, true, &mut None);
                },
            );
            output.textures_delta.clear();
            fn collect(shape: &eframe::egui::Shape, texts: &mut Vec<String>) {
                match shape {
                    eframe::egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
                    eframe::egui::Shape::Vec(children) => {
                        for child in children {
                            collect(child, texts);
                        }
                    }
                    _ => {}
                }
            }
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
            assert!(
                texts.iter().any(|text| text == "Withheld from model"),
                "expected the withholding banner: {texts:?}"
            );
            assert!(
                texts.iter().any(|text| text.contains("last row marker")),
                "expected the full local output to remain visible: {texts:?}"
            );
            Ok(())
        })
    }

    #[test]
    fn output_height_survives_a_format_change_after_dragging() {
        let ctx = Context::default();
        let resize_id = Id::new("result-height");
        let text = "tool output\n".repeat(100);
        let frame = |events, format, text| {
            let mut grip = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 640.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ScrollArea::vertical()
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            AgentChatToolResult::show_output(
                                ui,
                                Id::new(format),
                                Some(resize_id),
                                text,
                            );
                        });
                    grip = ctx
                        .read_response(resize_id.with("grip"))
                        .map(|response| response.rect.center());
                },
            );
            output.textures_delta.clear();
            (grip.unwrap(), output.platform_output.cursor_icon)
        };
        let (grip, _) = frame(Vec::new(), "json", &text);
        assert_eq!(
            frame(vec![Event::PointerMoved(grip)], "json", &text).1,
            CursorIcon::ResizeVertical,
        );
        let pointer_button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![pointer_button(grip, true)], "json", &text);
        let end = grip + Vec2::new(0.0, 60.0);
        assert_eq!(
            frame(vec![Event::PointerMoved(end)], "json", &text).1,
            CursorIcon::ResizeVertical,
        );
        assert_eq!(
            ctx.data(|data| data.get_temp::<f32>(resize_id)),
            Some(AgentChatToolResult::DEFAULT_PREVIEW_HEIGHT + 60.0),
        );
        let (resized, _) = frame(vec![pointer_button(end, false)], "json", &text);
        assert_eq!(resized.y, end.y);
        assert_eq!(frame(Vec::new(), "text", "short output").0.y, resized.y);
    }

    #[test]
    fn paging_preserves_characters_split_by_the_byte_limit() -> Result<()> {
        let mut text = "x".repeat(AgentChatToolResult::PREVIEW_BYTES - 1);
        text.push_str("界尾\n");
        let result = AgentChatToolResult {
            index: 0,
            output: CliOutput::facet_with_text(text, |text, writer, _scope| {
                writer.write_all(text.as_bytes())?;
                Ok(())
            }),
            status: AgentChatToolResultStatus::TooLarge {
                allowance_tokens: 512,
                actual_tokens: 1024,
                actual_tokens_capped: false,
                runner_headroom_tokens: 4096,
            },
            model_text: None,
            estimated_response_tokens: None,
            execution_duration: None,
        };
        CancellationToken::new().with_scope(|scope| {
            let (first, next) = result.render_preview(OutputFormat::Text, 0, &scope)?;
            let next = next.unwrap();
            assert_eq!(next, AgentChatToolResult::PREVIEW_BYTES - 1);
            assert_eq!(first.len(), next);
            let (last, end) = result.render_preview(OutputFormat::Text, next, &scope)?;
            assert_eq!(last, "界尾\n");
            assert!(end.is_none());
            Ok(())
        })
    }
}
