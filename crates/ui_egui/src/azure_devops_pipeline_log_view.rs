mod azure_devops_pipeline_log_line;
mod azure_devops_pipeline_log_marker;
mod azure_devops_pipeline_log_view_state;

use self::azure_devops_pipeline_log_line::AzureDevOpsPipelineLogLine;
use self::azure_devops_pipeline_log_marker::AzureDevOpsPipelineLogMarker;
use self::azure_devops_pipeline_log_view_state::AzureDevOpsPipelineLogViewState;
use crate::response_tooltip::ResponseTooltip;
use crate::terminal_text_style::TerminalTextStyle;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLog;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Frame;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::text::LayoutJob;
use eframe::egui::vec2;
use std::fmt;
use std::sync::Arc;
use teamy_tracing::gui::escape_display;

/// Indexed log text prepared once per response so the GUI lays out only visible rows.
pub(crate) struct AzureDevOpsPipelineLogView {
    raw: Arc<AzureDevOpsBuildLog>,
    lines: Vec<AzureDevOpsPipelineLogLine>,
    raw_columns: usize,
    message_columns: usize,
}

impl fmt::Debug for AzureDevOpsPipelineLogView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AzureDevOpsPipelineLogView")
            .field("line_count", &self.lines.len())
            .finish_non_exhaustive()
    }
}

impl AzureDevOpsPipelineLogView {
    pub(crate) fn new(raw: Arc<AzureDevOpsBuildLog>) -> Self {
        let (lines, raw_columns, message_columns) = Self::index(&raw.text);
        Self {
            raw,
            lines,
            raw_columns,
            message_columns,
        }
    }

    fn index(raw: &str) -> (Vec<AzureDevOpsPipelineLogLine>, usize, usize) {
        let mut lines: Vec<AzureDevOpsPipelineLogLine> = Vec::new();
        let mut groups = Vec::new();
        let mut style = TerminalTextStyle::default();
        let mut offset = 0;
        let mut raw_columns = 0;
        let mut message_columns = 0;
        for source in raw.split_inclusive('\n') {
            let line = AzureDevOpsPipelineLogLine::new(source, offset, style);
            raw_columns = raw_columns.max(text_columns(&raw[line.raw.clone()]));
            let mut width = 0;
            style.segments(&raw[line.message.clone()], |segment, _| {
                width += text_columns(segment);
            });
            message_columns = message_columns.max(width);
            offset += source.len();
            let marker = line.marker;
            lines.push(line);
            match marker {
                Some(AzureDevOpsPipelineLogMarker::Group) => groups.push(lines.len() - 1),
                Some(AzureDevOpsPipelineLogMarker::EndGroup) => {
                    if let Some(start) = groups.pop() {
                        let end = lines.len();
                        lines[start].group_end = Some(end);
                    }
                }
                _ => {}
            }
        }
        let end = lines.len();
        for group in groups {
            lines[group].group_end = Some(end);
        }
        (lines, raw_columns, message_columns)
    }

    pub(crate) fn show(&self, ui: &mut Ui) {
        let id = ui.make_persistent_id("pipeline-log");
        let mut state: AzureDevOpsPipelineLogViewState =
            ui.data_mut(|data| data.remove_temp(id).unwrap_or_default());
        let current_log = Arc::downgrade(&self.raw);
        if !state.log.ptr_eq(&current_log) {
            state.log = current_log;
            state.collapsed.retain(|&line| {
                self.lines
                    .get(line)
                    .is_some_and(|line| line.group_end.is_some())
            });
            state.update_visible_rows(&self.lines);
            self.update_matches(&mut state);
        }

        let jump = ui
            .horizontal_wrapped(|ui| self.show_controls(ui, &mut state))
            .inner;
        if self.lines.is_empty() {
            ui.weak("The log is empty.");
        } else {
            let jump_to = jump.and_then(|line| state.expose_match(line, &self.lines));
            let toggled_group = Frame::new()
                .fill(TerminalTextStyle::BACKGROUND)
                .corner_radius(6)
                .inner_margin(Margin::same(8))
                .show(ui, |ui| self.show_rows(ui, &state, jump_to))
                .inner;
            if let Some(group) = toggled_group {
                state.toggle_group(group);
                state.update_visible_rows(&self.lines);
                ui.ctx().request_repaint();
            }
        }
        ui.data_mut(|data| data.insert_temp(id, state));
    }

    fn show_controls(
        &self,
        ui: &mut Ui,
        state: &mut AzureDevOpsPipelineLogViewState,
    ) -> Option<usize> {
        let raw_changed = ui
            .add(ShellCheckbox::new(&mut state.show_raw, "Raw log"))
            .changed();
        if raw_changed {
            state.update_visible_rows(&self.lines);
        }

        let query = ui.add(
            TextEdit::singleline(&mut state.query)
                .desired_width(160.0)
                .hint_text("Find in log"),
        );
        let mut jump = query.changed() || raw_changed;
        if jump {
            self.update_matches(state);
        }
        if !state.query.is_empty() {
            let count = state.matches.len();
            if let Some(matched) = &mut state.selected_match {
                ui.weak(format!("{} of {count}", *matched + 1));
                if ui.button("Previous match").clicked() {
                    *matched = matched.checked_sub(1).unwrap_or(count - 1);
                    jump = true;
                }
                let keyboard_next =
                    query.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if ui.button("Next match").clicked() || keyboard_next {
                    *matched = (*matched + 1) % count;
                    jump = true;
                }
            } else {
                ui.weak("No matches");
            }
        }

        let copy_label = if state.show_raw {
            "Copy raw log"
        } else {
            "Copy log"
        };
        if ui
            .add_enabled(!self.lines.is_empty(), Button::new(copy_label))
            .clicked()
        {
            let text = if state.show_raw {
                self.raw.text.as_str().to_owned()
            } else {
                self.formatted_text()
            };
            ui.ctx().copy_text(text);
        }

        if jump {
            state.selected_match.map(|index| state.matches[index])
        } else {
            None
        }
    }

    fn show_rows(
        &self,
        ui: &mut Ui,
        state: &AzureDevOpsPipelineLogViewState,
        jump_to: Option<usize>,
    ) -> Option<usize> {
        ui.spacing_mut().item_spacing.y = 0.0;
        let font = TextStyle::Monospace.resolve(ui.style());
        let row_height = ui
            .text_style_height(&TextStyle::Monospace)
            .max(ui.spacing().interact_size.y);
        let glyph_width = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        let digits = self.lines.len().to_string().len();
        let number_width = glyph_width * digits as f32;
        let gutter_width = number_width + 36.0;
        let max_columns = if state.show_raw {
            self.raw_columns
        } else {
            self.message_columns
        };
        let log_width = gutter_width + glyph_width * max_columns as f32 + 8.0;
        let selected = state.selected_match.map(|index| state.matches[index]);

        let mut scroll = ScrollArea::both()
            .id_salt("pipeline-log-scroll")
            .auto_shrink([false; 2]);
        if let Some(row) = jump_to {
            let row_top = row as f32 * row_height;
            let center = ui.available_height() * 0.5 - row_height * 0.5;
            scroll = scroll.vertical_scroll_offset((row_top - center).max(0.0));
        }
        scroll
            .show_rows(ui, row_height, state.visible.len(), |ui, visible| {
                let width = ui.available_width().max(log_width);
                let mut toggled_group = None;
                ui.set_min_width(width);
                for &index in &state.visible[visible] {
                    let line = &self.lines[index];
                    let (rect, _) = ui.allocate_exact_size(vec2(width, row_height), Sense::hover());
                    if selected == Some(index) {
                        ui.painter()
                            .rect_filled(rect, 0.0, Color32::from_rgb(63, 58, 43));
                    }
                    ui.scope_builder(
                        UiBuilder::new()
                            .id_salt(index)
                            .max_rect(rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.add_sized(
                                vec2(number_width + 2.0, row_height),
                                Label::new(
                                    RichText::new(format!("{:>digits$}", index + 1))
                                        .monospace()
                                        .color(Color32::from_gray(150)),
                                ),
                            );
                            if !state.show_raw && line.group_end.is_some() {
                                let collapsed = state.collapsed.contains(&index);
                                let glyph = if collapsed { "+" } else { "-" };
                                let caption = if collapsed {
                                    "Expand log group"
                                } else {
                                    "Collapse log group"
                                };
                                if ui
                                    .add_sized(
                                        vec2(18.0, row_height),
                                        Button::new(
                                            RichText::new(glyph)
                                                .monospace()
                                                .color(TerminalTextStyle::FOREGROUND),
                                        )
                                        .frame(false),
                                    )
                                    .tooltip_above(caption)
                                    .clicked()
                                {
                                    toggled_group = Some(index);
                                }
                            } else {
                                ui.add_space(18.0);
                            }
                            let mut style = line.initial_style;
                            let layout = if state.show_raw {
                                LayoutJob::simple_singleline(
                                    escape_display(&self.raw.text[line.raw.clone()]),
                                    font.clone(),
                                    TerminalTextStyle::FOREGROUND,
                                )
                            } else {
                                let foreground = line.marker.map_or(
                                    TerminalTextStyle::FOREGROUND,
                                    AzureDevOpsPipelineLogMarker::color,
                                );
                                style.layout_job(
                                    &self.raw.text[line.message.clone()],
                                    &font,
                                    foreground,
                                )
                            };
                            ui.add(
                                Label::new(layout)
                                    .selectable(true)
                                    .wrap_mode(TextWrapMode::Extend),
                            );
                        },
                    );
                }
                toggled_group
            })
            .inner
    }

    fn update_matches(&self, state: &mut AzureDevOpsPipelineLogViewState) {
        state.matches.clear();
        let needle = state.query.to_lowercase();
        if !needle.is_empty() {
            for (index, line) in self.lines.iter().enumerate() {
                if !state.show_raw && line.marker == Some(AzureDevOpsPipelineLogMarker::EndGroup) {
                    continue;
                }
                let range = if state.show_raw {
                    line.raw.clone()
                } else {
                    line.message.clone()
                };
                let text = &self.raw.text[range];
                let matched = if state.show_raw {
                    escape_display(text).to_lowercase().contains(&needle)
                } else if text.contains('\x1b') {
                    plain_terminal_text(text).to_lowercase().contains(&needle)
                } else {
                    text.to_lowercase().contains(&needle)
                };
                if matched {
                    state.matches.push(index);
                }
            }
        }
        state.selected_match = (!state.matches.is_empty()).then_some(0);
    }

    fn formatted_text(&self) -> String {
        let mut output = String::with_capacity(self.raw.text.len());
        for line in &self.lines {
            if line.marker != Some(AzureDevOpsPipelineLogMarker::EndGroup) {
                let mut style = TerminalTextStyle::default();
                style.segments(&self.raw.text[line.message.clone()], |segment, _| {
                    output.push_str(&escape_display(segment));
                });
                output.push('\n');
            }
        }
        output
    }
}

fn text_columns(text: &str) -> usize {
    text.chars().map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

fn plain_terminal_text(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    TerminalTextStyle::default().segments(text, |segment, _| plain.push_str(segment));
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_numbered_rows_and_finds_matches_inside_nested_groups() {
        let source = concat!(
            "2025-01-01T00:00:00.1234567Z ##[group]Outer\r\n",
            "##[group]Inner\n",
            "\x1b[31mwarning\n",
            "still red\x1b[0m\n",
            "##[endgroup]\n",
            "##[endgroup]\n",
            "unrelated ##[warning]text",
        );
        let (lines, _, _) = AzureDevOpsPipelineLogView::index(source);
        assert_eq!(lines.len(), 7);
        assert_eq!(&source[lines[0].message.clone()], "Outer");
        assert_eq!(lines[0].group_end, Some(6));
        assert_eq!(lines[1].group_end, Some(5));
        assert_eq!(lines[6].marker, None);

        let mut state = AzureDevOpsPipelineLogViewState::default();
        state.toggle_group(0);
        state.toggle_group(1);
        state.update_visible_rows(&lines);
        assert_eq!(state.visible, [0, 6]);
        assert_eq!(state.expose_match(3, &lines), Some(3));
        assert_eq!(state.visible, [0, 1, 2, 3, 6]);
        state.show_raw = true;
        state.update_visible_rows(&lines);
        assert_eq!(state.visible, [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(plain_terminal_text("red\x1b[0m otherwise"), "red otherwise");
    }
}
