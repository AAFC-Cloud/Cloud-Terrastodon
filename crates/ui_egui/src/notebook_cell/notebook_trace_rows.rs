use crate::notebook_value_preview::notebook_value_preview;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::ShellPipelineStep;
use eframe::egui::Align2;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::pos2;
use eframe::egui::vec2;

/// Draw the actual row relationships captured by a filter, projection or map.
/// Indices refer to the original input, including equal and out-of-order rows.
pub(super) fn show(
    ui: &mut Ui,
    before: &ShellPipelineStep,
    after: &ShellPipelineStep,
    origins: &[usize],
) {
    let input_len = before.row_count().unwrap_or_default();
    let row_height = ui.text_style_height(&TextStyle::Monospace) + 9.0;
    let width = ui.available_width();
    let panel_width = (width * 0.395).floor();
    let height = row_height * input_len.clamp(1, 11) as f32;
    let heading = ui.text_style_height(&TextStyle::Body) + 10.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height + heading), Sense::hover());
    let id = ui.make_persistent_id("selected-input");
    let selected = ui.data(|data| data.get_temp::<usize>(id));
    let reveal = ui.data_mut(|data| data.remove_temp::<usize>(id.with("reveal")));
    let column =
        |ui: &mut Ui, side: &str, step: &ShellPipelineStep, x: f32, sources: Option<&[usize]>| {
            let area = Rect::from_min_size(pos2(x, rect.top()), vec2(panel_width, rect.height()));
            let mut ui = ui.new_child(UiBuilder::new().id_salt(side).max_rect(area));
            ui.spacing_mut().item_spacing.y = 0.0;
            let count = step.row_count().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.strong(side);
                ui.weak(format!("{} · {count}", step.command));
            });
            ui.add_space((area.top() + heading - ui.next_widget_position().y).max(0.0));
            let mut scroll = ScrollArea::vertical()
                .id_salt(side)
                .auto_shrink([false, false])
                .max_height(height);
            if let Some(target) = reveal.and_then(|source| match sources {
                Some(indices) => indices.iter().position(|index| *index == source),
                None => Some(source),
            }) {
                scroll = scroll.vertical_scroll_offset(
                    ((target as f32 + 0.5) * row_height - height / 2.0).max(0.0),
                );
            }
            let scrolled = scroll.show_rows(&mut ui, row_height, count, |ui, visible| {
                for index in visible {
                    let source = sources.map_or(index, |indices| indices[index]);
                    let (row, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), row_height),
                        Sense::click(),
                    );
                    let active = selected == Some(source);
                    if response.clicked() {
                        ui.data_mut(|data| {
                            data.insert_temp(id, source);
                            data.insert_temp(id.with("reveal"), source);
                        });
                        ui.ctx().request_repaint();
                    }
                    let visuals = ui.style().interact_selectable(&response, active);
                    let painter = ui.painter().with_clip_rect(row);
                    if response.hovered() || active {
                        painter.rect_filled(row, 2.0, visuals.weak_bg_fill);
                    }
                    let text = step
                        .row(index)
                        .map(notebook_value_preview)
                        .unwrap_or_default();
                    painter.text(
                        pos2(row.left() + 35.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        (index + 1).to_string(),
                        TextStyle::Small.resolve(ui.style()),
                        ui.visuals().weak_text_color(),
                    );
                    let bounds = painter.text(
                        pos2(row.left() + 44.0, row.center().y),
                        Align2::LEFT_CENTER,
                        &text,
                        TextStyle::Monospace.resolve(ui.style()),
                        visuals.text_color(),
                    );
                    if bounds.right() > row.right() {
                        response.tooltip_above(text);
                    }
                }
            });
            (scrolled.inner_rect, scrolled.state.offset.y)
        };
    let (left, left_offset) = column(ui, "Input", before, rect.left(), None);
    let (right, right_offset) = column(
        ui,
        "Output",
        after,
        rect.right() - panel_width,
        Some(origins),
    );
    let gap = Rect::from_min_max(left.right_top(), right.left_bottom());
    let painter = ui.painter().with_clip_rect(gap);
    // Paint the active connection last, above any crossing lines.
    for active in [false, true] {
        for (index, source) in origins.iter().copied().enumerate() {
            if active != (selected == Some(source)) {
                continue;
            }
            let y1 = left.top() + (source as f32 + 0.5) * row_height - left_offset;
            let y2 = right.top() + (index as f32 + 0.5) * row_height - right_offset;
            if !left.y_range().contains(y1) && !right.y_range().contains(y2) {
                continue;
            }
            let stroke = if active {
                Stroke::new(2.0, ui.visuals().hyperlink_color)
            } else {
                Stroke::new(1.0, ui.visuals().text_color().gamma_multiply(0.35))
            };
            painter.line_segment([pos2(gap.left(), y1), pos2(gap.right(), y2)], stroke);
        }
    }
}
