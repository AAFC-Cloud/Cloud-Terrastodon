use crate::reflected_object_format::ReflectedObjectFormat;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use facet::Def;
use facet_reflect::Peek;
use std::collections::HashSet;

const ROW_HEIGHT: f32 = 24.0;
const HEADER_HEIGHT: f32 = 24.0;
const MAX_DEPTH: usize = 8;
const LIST_PAGE_SIZE: usize = 50;
const MIN_INSPECTOR_HEIGHT: f32 = 96.0;
const MAX_INSPECTOR_HEIGHT: f32 = 340.0;

struct InspectorRow<'a> {
    path: String,
    depth: usize,
    name: String,
    type_name: String,
    value: Option<ReflectedValue<'a>>,
    redacted: bool,
    expandable: bool,
}

/// Recursive Azure-style table-within-a-table (`Column | Data type | Value`) and
/// formatted JSON inspector for any Facet-reflected value.
#[derive(Debug)]
pub struct ReflectedObjectInspector;

impl ReflectedObjectInspector {
    /// Storage ID tracking which nested object paths are expanded inside `inspector_id`.
    #[must_use]
    pub fn expanded_paths_id(inspector_id: Id) -> Id {
        inspector_id.with("nested-paths")
    }

    /// Storage ID tracking the selected [`ReflectedObjectFormat`] for a table.
    #[must_use]
    pub fn format_id(table_id: Id) -> Id {
        Id::new(("reflected-object-format-v1", table_id))
    }

    fn format_cache_id(table_id: Id) -> Id {
        Id::new(("reflected-object-format-cache-v1", table_id))
    }

    /// Load the selected detail format for `table_id` from persisted egui storage
    /// (cached in temp memory so repeated frames avoid JSON decoding).
    #[must_use]
    pub fn load_format(ctx: &Context, table_id: Id, has_summary: bool) -> ReflectedObjectFormat {
        let storage_id = Self::format_id(table_id);
        let cache_id = Self::format_cache_id(table_id);
        let saved = ctx.data_mut(|data| {
            if let Some(cached) = data.get_temp::<Option<ReflectedObjectFormat>>(cache_id) {
                return cached;
            }
            let decoded = data.get_persisted::<String>(storage_id).and_then(|text| {
                match facet_json::from_str::<ReflectedObjectFormat>(&text) {
                    Ok(format) => Some(format),
                    Err(error) => {
                        tracing::warn!(%error, "Cannot restore reflected object inspector format");
                        None
                    }
                }
            });
            data.insert_temp(cache_id, decoded);
            decoded
        });
        let format = saved.unwrap_or(if has_summary {
            ReflectedObjectFormat::Summary
        } else {
            ReflectedObjectFormat::Rich
        });
        if !has_summary && format == ReflectedObjectFormat::Summary {
            ReflectedObjectFormat::Rich
        } else {
            format
        }
    }

    /// Persist the chosen detail format for `table_id` across application restarts.
    pub fn save_format(ctx: &Context, table_id: Id, format: ReflectedObjectFormat) {
        let storage_id = Self::format_id(table_id);
        let cache_id = Self::format_cache_id(table_id);
        ctx.data_mut(|data| {
            data.insert_temp(cache_id, Some(format));
            match facet_json::to_string(&format) {
                Ok(text) => data.insert_persisted(storage_id, text),
                Err(error) => {
                    tracing::warn!(%error, "Cannot save reflected object inspector format");
                }
            }
        });
        ctx.request_repaint();
    }

    /// Render the compact format switcher bar (`Summary | Rich | JSON`) and return the active format.
    pub fn show_format_bar(
        ui: &mut Ui,
        table_id: Id,
        has_summary: bool,
        value: ReflectedValue<'_>,
    ) -> ReflectedObjectFormat {
        let mut format = Self::load_format(ui.ctx(), table_id, has_summary);
        let previous = format;
        ui.horizontal(|ui| {
            if has_summary
                && ui
                    .selectable_label(
                        format == ReflectedObjectFormat::Summary,
                        ReflectedObjectFormat::Summary.label(),
                    )
                    .clicked()
            {
                format = ReflectedObjectFormat::Summary;
            }
            for candidate in [ReflectedObjectFormat::Rich, ReflectedObjectFormat::Json] {
                if ui
                    .selectable_label(format == candidate, candidate.label())
                    .clicked()
                {
                    format = candidate;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("Copy JSON")
                    .tooltip_above("Copy redacted JSON for this object")
                    .clicked()
                {
                    ui.ctx().copy_text(value.redacted_json_pretty());
                }
            });
        });
        if format != previous {
            Self::save_format(ui.ctx(), table_id, format);
        }
        format
    }

    /// Deterministically estimate the vertical height required to display `value` in `format`,
    /// accounting for currently expanded nested paths so virtualized outer tables keep stable scroll height.
    #[must_use]
    pub fn estimated_height(
        ctx: &Context,
        inspector_id: Id,
        value: ReflectedValue<'_>,
        format: ReflectedObjectFormat,
    ) -> f32 {
        match format {
            ReflectedObjectFormat::Summary => MIN_INSPECTOR_HEIGHT,
            ReflectedObjectFormat::Json => {
                let lines = value.redacted_json_pretty().lines().count().clamp(4, 16);
                let line_count = u16::try_from(lines).unwrap_or(16);
                (28.0 + f32::from(line_count) * 16.5)
                    .clamp(MIN_INSPECTOR_HEIGHT, MAX_INSPECTOR_HEIGHT)
            }
            ReflectedObjectFormat::Rich => {
                let expanded = ctx
                    .data(|data| {
                        data.get_temp::<HashSet<String>>(Self::expanded_paths_id(inspector_id))
                    })
                    .unwrap_or_default();
                let mut rows = Vec::new();
                collect_root_rows(value, &expanded, &mut rows);
                let row_count = u16::try_from(rows.len().clamp(1, 20)).unwrap_or(20);
                (HEADER_HEIGHT + 12.0 + f32::from(row_count) * ROW_HEIGHT)
                    .clamp(MIN_INSPECTOR_HEIGHT, MAX_INSPECTOR_HEIGHT)
            }
        }
    }

    /// Render the reflected object body in the chosen format (`Rich` or `Json`) inside `max_height`.
    pub fn show_body(
        ui: &mut Ui,
        inspector_id: Id,
        value: ReflectedValue<'_>,
        format: ReflectedObjectFormat,
        max_height: f32,
    ) {
        match format {
            ReflectedObjectFormat::Summary | ReflectedObjectFormat::Rich => {
                show_rich_table(ui, inspector_id, value, max_height);
            }
            ReflectedObjectFormat::Json => {
                show_json_view(ui, inspector_id, value, max_height);
            }
        }
    }
}

fn show_json_view(ui: &mut Ui, inspector_id: Id, value: ReflectedValue<'_>, max_height: f32) {
    let pretty = value.redacted_json_pretty();
    ScrollArea::both()
        .id_salt(inspector_id.with("json-scroll"))
        .max_height(max_height.max(48.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.add(
                Label::new(RichText::new(&pretty).monospace())
                    .selectable(true)
                    .wrap_mode(TextWrapMode::Extend),
            );
        });
}

fn show_rich_table(ui: &mut Ui, inspector_id: Id, value: ReflectedValue<'_>, max_height: f32) {
    let paths_id = ReflectedObjectInspector::expanded_paths_id(inspector_id);
    let mut expanded = ui
        .data(|data| data.get_temp::<HashSet<String>>(paths_id))
        .unwrap_or_default();
    let mut rows = Vec::new();
    collect_root_rows(value, &expanded, &mut rows);

    if rows.is_empty() {
        ui.weak("No fields to display.");
        return;
    }

    let available_width = ui.available_width().max(320.0);
    let col_name_width = (available_width * 0.28).clamp(130.0, 260.0);
    let col_type_width = (available_width * 0.22).clamp(100.0, 220.0);
    let col_value_width = (available_width - col_name_width - col_type_width - 28.0).max(120.0);
    let divider_color = UiThemeColors::table_divider_color(ui.visuals());

    let mut toggled = None;
    ScrollArea::vertical()
        .id_salt(inspector_id.with("rich-scroll"))
        .max_height(max_height.max(48.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            // Column header strip: [chevron] | Column | Data type | Value
            let (header_rect, _) =
                ui.allocate_exact_size(Vec2::new(available_width, HEADER_HEIGHT), Sense::hover());
            let mut header_ui = ui.new_child(
                eframe::egui::UiBuilder::new()
                    .max_rect(header_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            header_ui.add_space(24.0);
            allocate_cell(&mut header_ui, col_name_width, |ui| {
                ui.add(Label::new(RichText::new("Column").strong().small()).truncate());
            });
            allocate_cell(&mut header_ui, col_type_width, |ui| {
                ui.add(Label::new(RichText::new("Data type").strong().small()).truncate());
            });
            allocate_cell(&mut header_ui, col_value_width, |ui| {
                ui.add(Label::new(RichText::new("Value").strong().small()).truncate());
            });
            ui.painter().hline(
                header_rect.x_range(),
                header_rect.bottom(),
                Stroke::new(1.0, divider_color),
            );

            for (row_idx, row) in rows.iter().enumerate() {
                let is_open = expanded.contains(&row.path);
                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(available_width, ROW_HEIGHT), Sense::hover());
                let mut row_ui = ui.new_child(
                    eframe::egui::UiBuilder::new()
                        .id_salt(("nested-row", row_idx, &row.path))
                        .max_rect(row_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "nesting depth is bounded to MAX_DEPTH (8)"
                )]
                let indent = (row.depth as f32) * 14.0;
                row_ui.add_space(indent);
                if row.expandable {
                    let glyph = if is_open { "▾" } else { "▸" };
                    if row_ui
                        .add(
                            Button::new(glyph)
                                .frame(false)
                                .min_size(Vec2::new(20.0, 20.0)),
                        )
                        .tooltip_above(if is_open {
                            "Collapse nested object"
                        } else {
                            "Expand nested object"
                        })
                        .clicked()
                    {
                        toggled = Some(row.path.clone());
                    }
                } else {
                    row_ui.add_space(20.0);
                }

                let name_width = (col_name_width - indent).max(60.0);
                allocate_cell(&mut row_ui, name_width, |ui| {
                    ui.add(Label::new(&row.name).truncate())
                        .tooltip_above(&row.path);
                });
                allocate_cell(&mut row_ui, col_type_width, |ui| {
                    ui.add(
                        Label::new(RichText::new(&row.type_name).monospace().weak().small())
                            .truncate(),
                    )
                    .tooltip_above(&row.type_name);
                });
                allocate_cell(&mut row_ui, col_value_width, |ui| {
                    let display = if row.redacted {
                        "Redacted".to_owned()
                    } else if let Some(val) = row.value {
                        if row.expandable {
                            if is_open {
                                val.table_compound_summary()
                                    .unwrap_or_else(|| val.type_name_display())
                            } else {
                                val.redacted_json_compact()
                            }
                        } else {
                            val.table_text().unwrap_or_else(|| "—".to_owned())
                        }
                    } else {
                        "—".to_owned()
                    };
                    let text = if row.redacted || display == "—" {
                        RichText::new(&display).weak()
                    } else if row.expandable && !is_open {
                        RichText::new(&display).monospace()
                    } else {
                        RichText::new(&display)
                    };
                    let resp = ui
                        .add(Label::new(text).truncate().sense(Sense::click()))
                        .tooltip_above(&display);
                    resp.context_menu(|ui| {
                        if ui.button("Copy value").clicked() {
                            ui.ctx().copy_text(display.clone());
                            ui.close();
                        }
                        if ui.button("Copy field path").clicked() {
                            ui.ctx().copy_text(row.path.clone());
                            ui.close();
                        }
                    });
                });

                ui.painter().hline(
                    row_rect.x_range(),
                    row_rect.bottom(),
                    Stroke::new(0.5, divider_color),
                );
            }
        });

    if let Some(path) = toggled {
        if !expanded.remove(&path) {
            expanded.insert(path);
        }
        ui.data_mut(|data| data.insert_temp(paths_id, expanded));
        ui.ctx().request_repaint();
    }
}

fn allocate_cell(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let mut cell = ui.new_child(
        eframe::egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    cell.set_clip_rect(rect.intersect(ui.clip_rect()));
    add_contents(&mut cell);
}

fn collect_root_rows<'a>(
    value: ReflectedValue<'a>,
    expanded: &HashSet<String>,
    out: &mut Vec<InspectorRow<'a>>,
) {
    let Some(unwrapped) = value.table_value() else {
        out.push(InspectorRow {
            path: "value".to_owned(),
            depth: 0,
            name: "value".to_owned(),
            type_name: value.type_name_display(),
            value: None,
            redacted: false,
            expandable: false,
        });
        return;
    };
    if !collect_children(unwrapped.peek(), "", 0, expanded, out) {
        out.push(InspectorRow {
            path: "value".to_owned(),
            depth: 0,
            name: "value".to_owned(),
            type_name: unwrapped.type_name_display(),
            value: Some(unwrapped),
            redacted: false,
            expandable: false,
        });
    }
}

/// Append children of `peek` into `out`. Returns `true` if `peek` is a container whose
/// children were emitted directly, or `false` if `peek` is a scalar/leaf.
fn collect_children<'a>(
    peek: Peek<'a, 'static>,
    prefix: &str,
    depth: usize,
    expanded: &HashSet<String>,
    out: &mut Vec<InspectorRow<'a>>,
) -> bool {
    if depth >= MAX_DEPTH {
        return false;
    }
    if let Ok(option) = peek.into_option() {
        return option
            .value()
            .is_some_and(|inner| collect_children(inner, prefix, depth, expanded, out));
    }
    if let Ok(pointer) = peek.into_pointer() {
        return pointer
            .borrow_inner()
            .is_some_and(|inner| collect_children(inner, prefix, depth, expanded, out));
    }
    if let Ok(dynamic) = peek.into_dynamic_value() {
        if let Some(entries) = dynamic.object_iter() {
            for (key, child) in entries {
                push_child_row(prefix, key, child, depth, false, expanded, out);
            }
            return true;
        }
        if let Some(items) = dynamic.array_iter() {
            for (index, child) in items.take(LIST_PAGE_SIZE).enumerate() {
                let name = format!("[{index}]");
                push_child_row(prefix, &name, child, depth, false, expanded, out);
            }
            return true;
        }
        return false;
    }
    if let Ok(map) = peek.into_map() {
        let mut entries: Vec<_> = map
            .iter()
            .enumerate()
            .map(|(index, (key, val))| {
                let key_name = if matches!(key.shape().def, Def::Scalar) {
                    key.to_string()
                } else {
                    format!("[{index}]")
                };
                (key_name, val)
            })
            .collect();
        entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
        for (key_name, val) in entries.into_iter().take(LIST_PAGE_SIZE) {
            push_child_row(prefix, &key_name, val, depth, false, expanded, out);
        }
        return true;
    }
    if let Ok(list) = peek.into_list_like() {
        for (index, child) in list.iter().take(LIST_PAGE_SIZE).enumerate() {
            let name = format!("[{index}]");
            push_child_row(prefix, &name, child, depth, false, expanded, out);
        }
        return true;
    }
    if ReflectedValue::scalar_proxy_text(peek).is_some() {
        return false;
    }
    if let Ok(record) = peek.into_struct() {
        for (index, field) in record.ty().fields.iter().enumerate() {
            let name = field.effective_name();
            if field.is_sensitive() {
                let path = join_path(prefix, name);
                out.push(InspectorRow {
                    path,
                    depth,
                    name: name.to_owned(),
                    type_name: ReflectedValue::shape_type_name(field.shape()),
                    value: None,
                    redacted: true,
                    expandable: false,
                });
            } else if let Ok(child) = record.field(index) {
                push_child_row(prefix, name, child, depth, false, expanded, out);
            }
        }
        return true;
    }
    if let Ok(enumeration) = peek.into_enum()
        && let Ok(variant) = enumeration.active_variant()
        && !variant.data.fields.is_empty()
    {
        for (index, field) in variant.data.fields.iter().enumerate() {
            let name = field.effective_name();
            if field.is_sensitive() {
                let path = join_path(prefix, name);
                out.push(InspectorRow {
                    path,
                    depth,
                    name: name.to_owned(),
                    type_name: ReflectedValue::shape_type_name(field.shape()),
                    value: None,
                    redacted: true,
                    expandable: false,
                });
            } else if let Ok(Some(child)) = enumeration.field(index) {
                push_child_row(prefix, name, child, depth, false, expanded, out);
            }
        }
        return true;
    }
    false
}

fn push_child_row<'a>(
    prefix: &str,
    name: &str,
    child: Peek<'a, 'static>,
    depth: usize,
    redacted: bool,
    expanded: &HashSet<String>,
    out: &mut Vec<InspectorRow<'a>>,
) {
    let path = join_path(prefix, name);
    let reflected = ReflectedValue::from_peek(child);
    let type_name = reflected.type_name_display();
    let expandable = !redacted && depth + 1 < MAX_DEPTH && reflected.is_complex();
    let is_open = expandable && expanded.contains(&path);
    out.push(InspectorRow {
        path: path.clone(),
        depth,
        name: name.to_owned(),
        type_name,
        value: (!redacted).then_some(reflected),
        redacted,
        expandable,
    });
    if is_open {
        let _ = collect_children(child, &path, depth + 1, expanded, out);
    }
}

fn join_path(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else if name.starts_with('[') {
        format!("{prefix}{name}")
    } else {
        format!("{prefix}.{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use facet::Facet;

    #[derive(Facet)]
    struct NestedSku {
        name: String,
        tier: String,
    }

    #[derive(Facet)]
    struct SampleStorage {
        name: String,
        sku: NestedSku,
        #[facet(sensitive)]
        access_key: String,
    }

    fn all_texts(frame: &FullOutput) -> Vec<String> {
        frame
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn rich_inspector_renders_columns_types_compact_json_and_expands_recursively() {
        let sample = SampleStorage {
            name: "storage01".to_owned(),
            sku: NestedSku {
                name: "Standard_LRS".to_owned(),
                tier: "Standard".to_owned(),
            },
            access_key: "super-secret-value".to_owned(),
        };
        let value = ReflectedValue::new(&sample);
        let ctx = Context::default();
        let inspector_id = Id::new("sample-inspector");

        let draw = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 420.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ReflectedObjectInspector::show_body(
                        ui,
                        inspector_id,
                        value,
                        ReflectedObjectFormat::Rich,
                        300.0,
                    );
                },
            );
            output.textures_delta.clear();
            output
        };

        let collapsed = draw(vec![]);
        let texts = all_texts(&collapsed);
        assert!(texts.iter().any(|t| t == "Column"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Data type"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Value"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "NestedSku"), "{texts:?}");
        assert!(
            texts
                .iter()
                .any(|t| t.contains(r#"{"name":"Standard_LRS","tier":"Standard"}"#)),
            "{texts:?}"
        );
        assert!(texts.iter().any(|t| t == "Redacted"), "{texts:?}");
        assert!(
            !texts.iter().any(|t| t.contains("super-secret-value")),
            "sensitive field must never leak: {texts:?}"
        );
        assert!(!texts.iter().any(|t| t == "tier"), "{texts:?}");

        // Click the `▸` expander on `sku` to open nested rows recursively.
        let chevron = collapsed
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == "▸" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("sku expander chevron");
        for pressed in [true, false] {
            draw(vec![
                Event::PointerMoved(chevron),
                Event::PointerButton {
                    pos: chevron,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        let expanded = draw(vec![]);
        let expanded_texts = all_texts(&expanded);
        assert!(
            expanded_texts.iter().any(|t| t == "tier"),
            "{expanded_texts:?}"
        );
        assert!(
            expanded_texts.iter().any(|t| t == "Standard_LRS"),
            "{expanded_texts:?}"
        );

        // Verify JSON view also redacts sensitive fields.
        let json = value.redacted_json_pretty();
        assert!(json.contains("Standard_LRS"), "{json}");
        assert!(json.contains("<redacted>"), "{json}");
        assert!(!json.contains("super-secret-value"), "{json}");
    }

    #[test]
    fn inspector_format_persists_across_temp_cache_invalidation() {
        let ctx = Context::default();
        let table_id = Id::new("persisted-inspector-format-test");
        assert_eq!(
            ReflectedObjectInspector::load_format(&ctx, table_id, false),
            ReflectedObjectFormat::Rich
        );
        assert_eq!(
            ReflectedObjectInspector::load_format(&ctx, table_id, true),
            ReflectedObjectFormat::Summary
        );

        for format in [
            ReflectedObjectFormat::Json,
            ReflectedObjectFormat::Rich,
            ReflectedObjectFormat::Summary,
        ] {
            ReflectedObjectInspector::save_format(&ctx, table_id, format);
            // Evict the temp cache to confirm decoding from persisted egui storage.
            ctx.data_mut(|data| {
                data.remove::<Option<ReflectedObjectFormat>>(
                    ReflectedObjectInspector::format_cache_id(table_id),
                );
            });
            assert_eq!(
                ReflectedObjectInspector::load_format(&ctx, table_id, true),
                format
            );
            let expected_without_summary = if format == ReflectedObjectFormat::Summary {
                ReflectedObjectFormat::Rich
            } else {
                format
            };
            assert_eq!(
                ReflectedObjectInspector::load_format(&ctx, table_id, false),
                expected_without_summary
            );
        }
    }
}
