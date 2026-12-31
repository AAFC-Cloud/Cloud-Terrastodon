use crate::reflected_table_column_widths::ReflectedTableColumnWidths;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_theme_resource::ShellThemeResource;
use crate::table_column_header_drag::TableColumnHeaderDrag;
use crate::table_column_resize_drag::TableColumnResizeDrag;
use crate::table_column_spec::TableColumnSpec;
use eframe::egui::Area;
use eframe::egui::CursorIcon;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Order;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Rangef;
use eframe::egui::Rect;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextStyle;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetText;
use eframe::egui::WidgetType;
use std::ops::Range;

/// Computed column widths, visible/collapsed partition, and shared header-reorder
/// and Excel-style cascade-resize interactions for a virtualized table.
#[derive(Clone, Debug)]
pub struct TableColumnLayout {
    widths: Vec<f32>,
    visible_indices: Vec<usize>,
    leading_collapsed: Range<usize>,
    trailing_collapsed_after: Vec<Range<usize>>,
}

impl TableColumnLayout {
    /// Width of the fallback double-divider column rendered when every column
    /// has been shrunk to `0.0`, keeping the table recoverable by drag or double-click.
    pub const ALL_COLLAPSED_ANCHOR_WIDTH: f32 = 16.0;
    const RESIZE_HANDLE_HALF_WIDTH: f32 = 4.5;

    #[must_use]
    pub fn compute(
        specs: &[TableColumnSpec<'_>],
        saved_widths: &ReflectedTableColumnWidths,
        available_width: f32,
        fixed_prefix_width: f32,
        item_spacing_x: f32,
    ) -> Self {
        let mut widths: Vec<f32> = specs
            .iter()
            .map(|spec| {
                saved_widths
                    .widths
                    .get(spec.key)
                    .copied()
                    .map_or(spec.default_width, ReflectedTableColumnWidths::normalize)
            })
            .collect();

        // Give un-resized remainder columns any leftover viewport room so initial
        // layouts fill the table cleanly while still staying 100% shrinkable to 0.
        let unresized_remainders: Vec<usize> = specs
            .iter()
            .enumerate()
            .filter_map(|(index, spec)| {
                (spec.fill_remainder
                    && !saved_widths.widths.contains_key(spec.key)
                    && !ReflectedTableColumnWidths::is_collapsed(widths[index]))
                .then_some(index)
            })
            .collect();
        if !unresized_remainders.is_empty() && available_width.is_finite() {
            let visible_count = widths
                .iter()
                .filter(|&&width| !ReflectedTableColumnWidths::is_collapsed(width))
                .count();
            let prefix_gaps = if fixed_prefix_width > 0.0 && visible_count > 0 {
                item_spacing_x
            } else {
                0.0
            };
            let between_gaps = visible_count.saturating_sub(1) as f32 * item_spacing_x;
            let used = fixed_prefix_width
                + prefix_gaps
                + between_gaps
                + widths.iter().copied().sum::<f32>();
            let extra = (available_width - used).max(0.0);
            if extra > 0.0 {
                let share = extra / unresized_remainders.len() as f32;
                for index in unresized_remainders {
                    widths[index] += share;
                }
            }
        }

        let visible_indices: Vec<usize> = widths
            .iter()
            .enumerate()
            .filter_map(|(index, &width)| {
                (!ReflectedTableColumnWidths::is_collapsed(width)).then_some(index)
            })
            .collect();

        let (leading_collapsed, trailing_collapsed_after) = if visible_indices.is_empty() {
            (0..specs.len(), Vec::new())
        } else {
            let leading = 0..visible_indices[0];
            let mut trailing = Vec::with_capacity(visible_indices.len());
            for (pos, &col_idx) in visible_indices.iter().enumerate() {
                let next_visible = visible_indices.get(pos + 1).copied().unwrap_or(specs.len());
                trailing.push((col_idx + 1)..next_visible);
            }
            (leading, trailing)
        };

        Self {
            widths,
            visible_indices,
            leading_collapsed,
            trailing_collapsed_after,
        }
    }

    #[must_use]
    pub fn widths(&self) -> &[f32] {
        &self.widths
    }

    #[must_use]
    pub fn visible_indices(&self) -> &[usize] {
        &self.visible_indices
    }

    #[must_use]
    pub fn leading_collapsed(&self) -> Range<usize> {
        self.leading_collapsed.clone()
    }

    #[must_use]
    pub fn trailing_collapsed_after(&self, visible_pos: usize) -> Range<usize> {
        self.trailing_collapsed_after
            .get(visible_pos)
            .cloned()
            .unwrap_or(0..0)
    }

    #[must_use]
    pub fn width_at(&self, index: usize) -> f32 {
        self.widths.get(index).copied().unwrap_or(0.0)
    }

    #[must_use]
    pub fn total_width(&self, fixed_prefix_width: f32, item_spacing_x: f32) -> f32 {
        let data_cols = self.visible_indices.len().max(1);
        let data_width = if self.visible_indices.is_empty() {
            Self::ALL_COLLAPSED_ANCHOR_WIDTH
        } else {
            self.visible_indices
                .iter()
                .map(|&index| self.widths[index])
                .sum::<f32>()
        };
        let prefix_gap = if fixed_prefix_width > 0.0 {
            item_spacing_x
        } else {
            0.0
        };
        fixed_prefix_width
            + prefix_gap
            + data_width
            + data_cols.saturating_sub(1) as f32 * item_spacing_x
    }

    /// Render a single sortable, drag-reorderable column header cell.
    ///
    /// Keeps an inset along resize boundaries so click-to-sort, header drag-to-reorder,
    /// and edge drag-to-resize never fight for the same pixels.
    #[expect(
        clippy::too_many_arguments,
        reason = "Header rendering binds table identity, column metadata, sort state, and boundary insets explicitly"
    )]
    pub fn show_header_cell(
        &self,
        ui: &mut Ui,
        table_id: Id,
        visible_pos: usize,
        spec: TableColumnSpec<'_>,
        source_sort_column: usize,
        sort: &mut ReflectedTableSort,
        sort_id: Id,
        header_hint: Option<&str>,
    ) -> (Rect, Option<(String, String, bool)>) {
        let cell_rect = ui.max_rect();
        let has_leading_cue = if visible_pos == 0 {
            !self.leading_collapsed.is_empty()
        } else {
            !self.trailing_collapsed_after(visible_pos - 1).is_empty()
        };
        let left_inset = if visible_pos == 0 && !self.leading_collapsed.is_empty() {
            (cell_rect.width() * 0.25).min(7.5)
        } else if has_leading_cue {
            (cell_rect.width() * 0.22).min(5.0)
        } else {
            0.0
        };
        let right_inset = (cell_rect.width() * 0.25).min(6.5);
        let interact_rect = Rect::from_min_max(
            Pos2::new(
                (cell_rect.left() + left_inset).min(cell_rect.right()),
                cell_rect.top(),
            ),
            Pos2::new(
                (cell_rect.right() - right_inset).max(cell_rect.left()),
                cell_rect.bottom(),
            ),
        );

        let header_id = table_id.with(("col-header", spec.key));
        let resize_active = TableColumnResizeDrag::load(ui.ctx(), table_id).is_some();
        let sense = if resize_active {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let response = ui.interact(interact_rect, header_id, sense);
        response.widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Button,
                ui.is_enabled(),
                format!("{} column header", spec.label),
            )
        });

        let dragging_self = DragAndDrop::payload::<TableColumnHeaderDrag>(ui.ctx())
            .is_some_and(|payload| payload.table_id == table_id && payload.key == spec.key);
        let visuals = ui.style().interact(&response);
        if response.hovered() && !resize_active && !dragging_self {
            ui.painter()
                .rect_filled(cell_rect, visuals.corner_radius, visuals.weak_bg_fill);
        }

        let title = format!("{} {}", spec.label, sort.indicator(source_sort_column));
        let text_color = if dragging_self {
            ui.visuals().weak_text_color()
        } else {
            visuals.text_color()
        };
        let text_rect = Rect::from_min_max(
            Pos2::new(cell_rect.left() + 2.0, cell_rect.top()),
            Pos2::new(
                (cell_rect.right() - 2.0).max(cell_rect.left() + 2.0),
                cell_rect.bottom(),
            ),
        );
        if text_rect.width() > 1.0 {
            let galley = WidgetText::from(title).into_galley(
                ui,
                Some(TextWrapMode::Truncate),
                text_rect.width(),
                TextStyle::Button,
            );
            let text_pos = Pos2::new(
                text_rect.left(),
                text_rect.center().y - galley.size().y * 0.5,
            );
            ui.painter()
                .with_clip_rect(cell_rect)
                .galley(text_pos, galley, text_color);
        }

        if !resize_active {
            if response.drag_started_by(PointerButton::Primary) {
                response.dnd_set_drag_payload(TableColumnHeaderDrag {
                    table_id,
                    key: spec.key.to_owned(),
                    label: spec.label.to_owned(),
                });
            }
            if response.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
                    Area::new(table_id.with("col-header-drag-preview"))
                        .order(Order::Tooltip)
                        .current_pos(pointer + Vec2::new(12.0, 12.0))
                        .interactable(false)
                        .fade_in(false)
                        .show(ui.ctx(), |ui| {
                            Frame::popup(ui.style()).show(ui, |ui| {
                                ui.strong(spec.label);
                            });
                        });
                }
            }
            let from_right = response.secondary_clicked();
            if response.clicked() || from_right {
                sort.select(source_sort_column, from_right);
                ui.data_mut(|data| data.insert_temp(sort_id, *sort));
                ui.ctx().request_repaint();
            }
            if !DragAndDrop::has_any_payload(ui.ctx()) {
                response.tooltip_ui_above(|ui| {
                    if let Some(hint) = header_hint {
                        ui.label(hint);
                        ui.separator();
                    }
                    ui.label("Left-click to sort · Right-click to sort from end · Drag header to reorder");
                });
            }
        }

        let mut reorder = None;
        if let Some(payload) = DragAndDrop::payload::<TableColumnHeaderDrag>(ui.ctx())
            && payload.table_id == table_id
            && payload.key != spec.key
            && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
            && cell_rect.expand2(Vec2::new(4.0, 2.0)).contains(pointer)
        {
            let before = pointer.x < cell_rect.center().x;
            let insert_x = if before {
                cell_rect.left()
            } else {
                cell_rect.right()
            };
            let accent = ShellThemeResource::active(ui).palette.accent_color();
            let painter = ui.painter();
            painter.vline(insert_x, cell_rect.y_range(), Stroke::new(2.5, accent));
            painter.hline(
                insert_x - 3.5..=insert_x + 3.5,
                cell_rect.top() + 1.0,
                Stroke::new(2.0, accent),
            );
            painter.hline(
                insert_x - 3.5..=insert_x + 3.5,
                cell_rect.bottom() - 1.0,
                Stroke::new(2.0, accent),
            );
            if ui.input(|input| input.pointer.button_released(PointerButton::Primary)) {
                let _ = DragAndDrop::take_payload::<TableColumnHeaderDrag>(ui.ctx());
                reorder = Some((payload.key.clone(), spec.key.to_owned(), before));
            }
        }

        (cell_rect, reorder)
    }

    /// Render the minimal double-divider header cell when every column is collapsed to `0.0`.
    pub fn show_all_collapsed_header(&self, ui: &mut Ui) -> Rect {
        ui.max_rect()
    }

    /// Paint Excel-style column resize boundaries & collapsed double-divider cues (`||`)
    /// and handle single-column shrink-to-zero, continuous leftward cascade collapse,
    /// drag-right expand from zero, and double-click restore.
    ///
    /// Returns `true` when persisted column widths changed.
    #[expect(
        clippy::too_many_arguments,
        reason = "Overlay renders and updates column boundaries using explicit specs, header rectangles, vertical table range, spacing, and persisted widths"
    )]
    pub fn finish_resize_overlay(
        &self,
        ui: &mut Ui,
        table_id: Id,
        specs: &[TableColumnSpec<'_>],
        header_rects: &[Rect],
        all_collapsed_rect: Option<Rect>,
        table_y_range: Rangef,
        item_spacing_x: f32,
        saved_widths: &mut ReflectedTableColumnWidths,
    ) -> bool {
        if specs.is_empty() {
            return false;
        }
        let mut changed = false;
        let palette = ShellThemeResource::active(ui).palette;
        let accent = palette.accent_color();
        let subtle_line = palette.line_color();
        let active_drag = TableColumnResizeDrag::load(ui.ctx(), table_id);

        let apply_drag_widths = |drag: &TableColumnResizeDrag,
                                 pointer_x: f32,
                                 saved_widths: &mut ReflectedTableColumnWidths|
         -> bool {
            let mut updated = false;
            let delta_x = pointer_x - drag.anchor_x;
            let next_widths = ReflectedTableColumnWidths::apply_cascade_resize(
                &drag.initial_widths,
                drag.boundary_index,
                delta_x,
            );
            for (index, spec) in specs.iter().enumerate() {
                if let Some(&width) = next_widths.get(index)
                    && let Some(&initial) = drag.initial_widths.get(index)
                    && ((width - initial).abs() > 0.01
                        || saved_widths.widths.contains_key(spec.key)
                        || index == drag.boundary_index)
                {
                    let previous = saved_widths.widths.insert(spec.key.to_owned(), width);
                    if previous.is_none_or(|old| (old - width).abs() > 0.01) {
                        updated = true;
                    }
                }
            }
            updated
        };

        // 1. Continue or finish an active resize drag smoothly even as dragged boundaries
        // collapse past multiple preceding columns or move outside the original header rect.
        if let Some(drag) = active_drag.as_ref() {
            let (primary_down, pointer_pos) =
                ui.input(|input| (input.pointer.primary_down(), input.pointer.interact_pos()));
            if primary_down {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                if let Some(pointer) = pointer_pos {
                    changed |= apply_drag_widths(drag, pointer.x, saved_widths);
                    ui.painter()
                        .vline(pointer.x, table_y_range, Stroke::new(1.5, accent));
                }
            } else {
                TableColumnResizeDrag::clear(ui.ctx(), table_id);
            }
        }

        // Helper to render and interact with a boundary handle.
        let mut handle_boundary = |ui: &mut Ui,
                                   handle_rect: Rect,
                                   guide_x: f32,
                                   boundary_index: usize,
                                   collapsed_range: Option<Range<usize>>,
                                   id_tag: (&str, usize)| {
            let id = table_id.with(id_tag);
            let response = ui.interact(handle_rect, id, Sense::click_and_drag());
            let is_hovered = response.hovered() || response.dragged();
            if is_hovered {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                ui.painter()
                    .vline(guide_x, table_y_range, Stroke::new(1.5, accent));
            }

            if let Some(range) = collapsed_range {
                let names = specs[range.clone()]
                    .iter()
                    .map(|spec| spec.label)
                    .collect::<Vec<_>>()
                    .join(", ");
                response.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        ui.is_enabled(),
                        format!("Expand collapsed columns: {names}"),
                    )
                });
                let stroke = Stroke::new(
                    if is_hovered { 1.75 } else { 1.25 },
                    if is_hovered { accent } else { subtle_line },
                );
                let y_min = handle_rect.top() + 4.0;
                let y_max = (handle_rect.bottom() - 4.0).max(y_min);
                paint_excel_double_divider(
                    ui.painter(),
                    guide_x,
                    Rangef::new(y_min, y_max),
                    stroke,
                );
                if active_drag.is_none() {
                    response.clone().tooltip_above(format!(
                        "Collapsed: {names}\nDrag right to expand · Double-click to restore"
                    ));
                }
                if response.double_clicked() {
                    for spec in &specs[range] {
                        changed |= saved_widths.restore_key(spec.key);
                    }
                    TableColumnResizeDrag::clear(ui.ctx(), table_id);
                } else if response.drag_started_by(PointerButton::Primary)
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let anchor_x = ui
                        .input(|input| input.pointer.press_origin())
                        .unwrap_or(pointer)
                        .x;
                    let drag = TableColumnResizeDrag {
                        boundary_index,
                        anchor_x,
                        initial_widths: self.widths.clone(),
                    };
                    changed |= apply_drag_widths(&drag, pointer.x, saved_widths);
                    TableColumnResizeDrag::save(ui.ctx(), table_id, drag);
                }
            } else {
                if is_hovered && active_drag.is_none() {
                    response.clone().tooltip_above(
                            "Drag to resize (drag left past edge to collapse columns) · Double-click to reset width",
                        );
                }
                if response.double_clicked() {
                    if let Some(spec) = specs.get(boundary_index) {
                        changed |= saved_widths.restore_key(spec.key);
                    }
                    TableColumnResizeDrag::clear(ui.ctx(), table_id);
                } else if response.drag_started_by(PointerButton::Primary)
                    && let Some(pointer) = response.interact_pointer_pos()
                {
                    let anchor_x = ui
                        .input(|input| input.pointer.press_origin())
                        .unwrap_or(pointer)
                        .x;
                    let drag = TableColumnResizeDrag {
                        boundary_index,
                        anchor_x,
                        initial_widths: self.widths.clone(),
                    };
                    changed |= apply_drag_widths(&drag, pointer.x, saved_widths);
                    TableColumnResizeDrag::save(ui.ctx(), table_id, drag);
                }
            }
        };

        // 2. All columns collapsed fallback anchor.
        if self.visible_indices.is_empty() {
            if let Some(rect) = all_collapsed_rect {
                let last_index = specs.len() - 1;
                handle_boundary(
                    ui,
                    rect,
                    rect.center().x,
                    last_index,
                    Some(0..specs.len()),
                    ("all-collapsed", last_index),
                );
            }
            if changed {
                ReflectedTableColumnWidths::save(ui.ctx(), table_id, saved_widths);
            }
            return changed;
        }

        // 3. Leading collapsed columns before the first visible column.
        if !self.leading_collapsed.is_empty()
            && let Some(first_rect) = header_rects.first()
        {
            let x = first_rect.left();
            let handle_rect = Rect::from_min_max(
                Pos2::new(x - 2.0, first_rect.top()),
                Pos2::new(x + 7.0, first_rect.bottom()),
            );
            handle_boundary(
                ui,
                handle_rect,
                x + 2.0,
                self.leading_collapsed.end - 1,
                Some(self.leading_collapsed.clone()),
                ("leading-collapsed", self.leading_collapsed.end - 1),
            );
        }

        // 4. Right boundary of each visible column (including the last column!).
        let visible_count = self.visible_indices.len();
        for (visible_pos, &col_idx) in self.visible_indices.iter().enumerate() {
            let Some(&rect) = header_rects.get(visible_pos) else {
                continue;
            };
            let is_last = visible_pos + 1 == visible_count;
            let collapsed_after = self.trailing_collapsed_after(visible_pos);
            let boundary_x = if is_last {
                // Keep the last column's grab target reachable even when flush with the viewport.
                (rect.right() - 2.0).max(rect.left() + 2.0)
            } else {
                rect.right() + item_spacing_x * 0.5
            };

            if collapsed_after.is_empty() {
                let handle_rect = Rect::from_min_max(
                    Pos2::new(boundary_x - Self::RESIZE_HANDLE_HALF_WIDTH, rect.top()),
                    Pos2::new(boundary_x + Self::RESIZE_HANDLE_HALF_WIDTH, rect.bottom()),
                );
                handle_boundary(
                    ui,
                    handle_rect,
                    boundary_x,
                    col_idx,
                    None,
                    ("col-resize", col_idx),
                );
            } else {
                // Left zone resizes the visible column; right zone expands the collapsed run.
                let left_rect = Rect::from_min_max(
                    Pos2::new(boundary_x - 6.5, rect.top()),
                    Pos2::new(boundary_x - 0.5, rect.bottom()),
                );
                handle_boundary(
                    ui,
                    left_rect,
                    boundary_x - 2.0,
                    col_idx,
                    None,
                    ("col-resize", col_idx),
                );
                let expand_index = collapsed_after.end - 1;
                let right_rect = Rect::from_min_max(
                    Pos2::new(boundary_x - 0.5, rect.top()),
                    Pos2::new(boundary_x + 7.5, rect.bottom()),
                );
                handle_boundary(
                    ui,
                    right_rect,
                    boundary_x + 1.5,
                    expand_index,
                    Some(collapsed_after),
                    ("col-expand-collapsed", expand_index),
                );
            }
        }

        if changed {
            ReflectedTableColumnWidths::save(ui.ctx(), table_id, saved_widths);
        }
        changed
    }
}

fn paint_excel_double_divider(
    painter: &eframe::egui::Painter,
    center_x: f32,
    y_range: Rangef,
    stroke: Stroke,
) {
    if y_range.span() <= 0.0 {
        return;
    }
    painter.vline(center_x - 1.5, y_range, stroke);
    painter.vline(center_x + 1.5, y_range, stroke);
    painter.hline(center_x - 3.0..=center_x + 3.0, y_range.min, stroke);
    painter.hline(center_x - 3.0..=center_x + 3.0, y_range.max, stroke);
}
