use crate::reflected_object_format::ReflectedObjectFormat;
use crate::reflected_object_inspector_column::ReflectedObjectInspectorColumn;
use crate::reflected_object_inspector_node::ReflectedObjectInspectorNode;
use crate::reflected_object_inspector_sort::ReflectedObjectInspectorSort;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::TextEdit;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use egui_extras::Column;
use egui_extras::TableBuilder;
use facet_pretty::ColorMode;
use facet_pretty::PrettyPrinter;
use std::collections::HashSet;

const ROW_HEIGHT: f32 = 24.0;
const HEADER_HEIGHT: f32 = 24.0;
const FILTER_BAR_HEIGHT: f32 = 26.0;
const MIN_INSPECTOR_HEIGHT: f32 = 112.0;
const MAX_INSPECTOR_HEIGHT: f32 = 360.0;

/// Recursive Azure-style table-within-a-table (`Field | Data type | Value`) and
/// formatted JSON inspector for any Facet-reflected value.
#[derive(Debug)]
pub struct ReflectedObjectInspector;

impl ReflectedObjectInspector {
    /// Storage ID tracking which nested object paths are expanded inside `inspector_id`.
    #[must_use]
    pub fn expanded_paths_id(inspector_id: Id) -> Id {
        inspector_id.with("nested-paths")
    }

    /// Storage ID tracking the active column sort inside `inspector_id`.
    #[must_use]
    pub fn sort_id(inspector_id: Id) -> Id {
        inspector_id.with("sort")
    }

    /// Storage ID tracking the inline field filter string inside `inspector_id`.
    #[must_use]
    pub fn filter_id(inspector_id: Id) -> Id {
        inspector_id.with("filter")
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

    /// Render the compact format switcher bar (`Summary | Rich | JSON | Facet Pretty`) and return the active format.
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
            for candidate in [
                ReflectedObjectFormat::Rich,
                ReflectedObjectFormat::Json,
                ReflectedObjectFormat::FacetPretty,
            ] {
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
    /// accounting for currently expanded nested paths and active field filters so virtualized
    /// outer tables keep stable scroll height.
    #[must_use]
    pub fn estimated_height(
        ctx: &Context,
        inspector_id: Id,
        value: ReflectedValue<'_>,
        format: ReflectedObjectFormat,
    ) -> f32 {
        match format {
            ReflectedObjectFormat::Summary => MIN_INSPECTOR_HEIGHT,
            ReflectedObjectFormat::Json | ReflectedObjectFormat::FacetPretty => {
                let header = usize::from(
                    format == ReflectedObjectFormat::FacetPretty && value.has_field_shapes(),
                );
                let lines = (formatted_row(value, format).lines().count() + header).clamp(4, 16);
                let line_count = u16::try_from(lines).unwrap_or(16);
                (28.0 + f32::from(line_count) * 16.5)
                    .clamp(MIN_INSPECTOR_HEIGHT, MAX_INSPECTOR_HEIGHT)
            }
            ReflectedObjectFormat::Rich => {
                let (expanded, filter) = ctx.data(|data| {
                    (
                        data.get_temp::<HashSet<String>>(Self::expanded_paths_id(inspector_id))
                            .unwrap_or_default(),
                        data.get_temp::<String>(Self::filter_id(inspector_id))
                            .unwrap_or_default(),
                    )
                });
                let rows = ReflectedObjectInspectorNode::collect_visible_rows(
                    value,
                    &expanded,
                    &filter,
                    ReflectedObjectInspectorSort::default(),
                );
                let row_count = u16::try_from(rows.len().clamp(1, 20)).unwrap_or(20);
                (FILTER_BAR_HEIGHT + HEADER_HEIGHT + 16.0 + f32::from(row_count) * ROW_HEIGHT)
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
            ReflectedObjectFormat::Json | ReflectedObjectFormat::FacetPretty => {
                show_text_view(ui, inspector_id, value, format, max_height);
            }
        }
    }
}

fn formatted_row(value: ReflectedValue<'_>, format: ReflectedObjectFormat) -> String {
    if format == ReflectedObjectFormat::FacetPretty {
        PrettyPrinter::new()
            .with_colors(ColorMode::Never)
            .format_peek(value.peek())
    } else {
        value.redacted_json_pretty()
    }
}

fn row_schema(value: ReflectedValue<'_>) -> Option<String> {
    if !value.has_field_shapes() {
        return None;
    }
    let fields = ReflectedObjectInspectorNode::collect_visible_rows(
        value,
        &HashSet::new(),
        "",
        Default::default(),
    )
    .into_iter()
    .filter_map(|row| {
        let ty = value.field_shape(&row.name)?.display()?;
        Some(format!("{}: {ty}", row.name))
    })
    .collect::<Vec<_>>();
    (!fields.is_empty()).then(|| format!("{{ {} }}", fields.join(", ")))
}

fn show_text_view(
    ui: &mut Ui,
    inspector_id: Id,
    value: ReflectedValue<'_>,
    format: ReflectedObjectFormat,
    max_height: f32,
) {
    let pretty = formatted_row(value, format);
    ScrollArea::both()
        .id_salt(inspector_id.with(format.label()))
        .max_height(max_height.max(48.0))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if format == ReflectedObjectFormat::FacetPretty
                && let Some(schema) = row_schema(value)
            {
                ui.add(Label::new(RichText::new(schema).weak()).selectable(false));
            }
            ui.add(
                Label::new(RichText::new(&pretty).monospace())
                    .selectable(true)
                    .wrap_mode(TextWrapMode::Extend),
            );
        });
}

fn show_rich_table(ui: &mut Ui, inspector_id: Id, value: ReflectedValue<'_>, max_height: f32) {
    let paths_id = ReflectedObjectInspector::expanded_paths_id(inspector_id);
    let sort_id = ReflectedObjectInspector::sort_id(inspector_id);
    let filter_id = ReflectedObjectInspector::filter_id(inspector_id);
    let (mut expanded, mut sort, mut filter) = ui.data(|data| {
        (
            data.get_temp::<HashSet<String>>(paths_id)
                .unwrap_or_default(),
            data.get_temp::<ReflectedObjectInspectorSort>(sort_id)
                .unwrap_or_default(),
            data.get_temp::<String>(filter_id).unwrap_or_default(),
        )
    });

    let available_width = ui.available_width().max(320.0);
    let previous_filter = filter.clone();
    let mut filter_changed = false;
    ui.horizontal(|ui| {
        let input_width = (available_width * 0.45).clamp(150.0, 260.0);
        let response = ui.add(
            TextEdit::singleline(&mut filter)
                .id(filter_id.with("input"))
                .desired_width(input_width)
                .hint_text("Filter fields…"),
        );
        filter_changed |= response.changed();
        if !filter.is_empty()
            && ui
                .small_button("×")
                .tooltip_above("Clear field filter")
                .clicked()
        {
            filter.clear();
            filter_changed = true;
        }
    });
    if filter_changed || filter != previous_filter {
        ui.data_mut(|data| {
            if filter.is_empty() {
                data.remove::<String>(filter_id);
            } else {
                data.insert_temp(filter_id, filter.clone());
            }
        });
        ui.ctx().request_repaint();
    }

    let rows = ReflectedObjectInspectorNode::collect_visible_rows(value, &expanded, &filter, sort);
    let filtering = !filter.trim().is_empty();
    let col_name_width = (available_width * 0.28).clamp(130.0, 260.0);
    let col_type_width = (available_width * 0.22).clamp(100.0, 220.0);
    let col_value_width = (available_width - col_name_width - col_type_width - 28.0).max(120.0);

    let mut toggled = None;
    let mut sort_changed = false;
    let scroll_height = (max_height - FILTER_BAR_HEIGHT).max(48.0);
    if rows.is_empty() {
        ui.weak(if filtering {
            "No fields match the filter."
        } else {
            "No fields to display."
        });
        return;
    }
    ScrollArea::horizontal()
        .id_salt(inspector_id.with("rich-scroll"))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            TableBuilder::new(ui)
                .id_salt(inspector_id.with("fields"))
                .resizable(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .max_scroll_height(scroll_height)
                .column(Column::initial(col_name_width).at_least(90.0).clip(true))
                .column(Column::initial(col_type_width).at_least(72.0).clip(true))
                .column(Column::initial(col_value_width).at_least(80.0).clip(true))
                .header(HEADER_HEIGHT, |mut header| {
                    for column in [
                        ReflectedObjectInspectorColumn::Column,
                        ReflectedObjectInspectorColumn::DataType,
                        ReflectedObjectInspectorColumn::Value,
                    ] {
                        header.col(|ui| {
                            let label = sort.header_label(column);
                            if ui
                                .add(
                                    Button::new(RichText::new(label.as_ref()).strong().small())
                                        .frame(false)
                                        .truncate(),
                                )
                                .tooltip_above(format!(
                                    "Click to sort by {} (ascending, descending, or default order)",
                                    column.label()
                                ))
                                .clicked()
                            {
                                sort.toggle(column);
                                sort_changed = true;
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, rows.len(), |mut line| {
                        let row = &rows[line.index()];
                        line.col(|ui| {
                            #[expect(
                                clippy::cast_precision_loss,
                                reason = "nesting depth is bounded to MAX_DEPTH (8)"
                            )]
                            let indent = (row.depth as f32) * 14.0;
                            ui.add_space(indent);
                            if row.expandable {
                                let glyph = if row.is_open { "▾" } else { "▸" };
                                if ui
                                    .add(
                                        Button::new(glyph)
                                            .frame(false)
                                            .min_size(Vec2::new(20.0, 20.0)),
                                    )
                                    .tooltip_above(if row.is_open {
                                        "Collapse nested object"
                                    } else {
                                        "Expand nested object"
                                    })
                                    .clicked()
                                {
                                    toggled = Some(row.path.clone());
                                }
                            } else {
                                ui.add_space(20.0);
                            }

                            let name_text = if row.is_context {
                                RichText::new(&row.name).weak()
                            } else {
                                RichText::new(&row.name)
                            };
                            let tooltip = if row.is_context {
                                format!("{} · Ancestor shown for context", row.path)
                            } else {
                                row.path.clone()
                            };
                            ui.add(Label::new(name_text).truncate())
                                .tooltip_above(tooltip);
                        });
                        line.col(|ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(&row.type_name).monospace().weak().small(),
                                )
                                .truncate(),
                            )
                            .tooltip_above(&row.type_name);
                        });
                        line.col(|ui| {
                            let display = if row.redacted {
                                "Redacted".to_owned()
                            } else if row.expandable && row.is_open {
                                row.value
                                    .and_then(ReflectedValue::table_compound_summary)
                                    .unwrap_or_else(|| row.type_name.clone())
                            } else {
                                row.value_preview.clone()
                            };
                            let text = if row.redacted || display == "—" || row.is_context {
                                RichText::new(&display).weak()
                            } else if row.expandable && !row.is_open {
                                RichText::new(&display).monospace()
                            } else {
                                RichText::new(&display)
                            };
                            let resp = ui
                                .add(Label::new(text).truncate().sense(Sense::click()))
                                .tooltip_above(&display);
                            resp.context_menu(|ui| {
                                if ui.button("Copy value").clicked() {
                                    let copied = if row.redacted {
                                        "Redacted".to_owned()
                                    } else if row.expandable
                                        && let Some(val) = row.value
                                    {
                                        val.redacted_json_pretty()
                                    } else {
                                        display.clone()
                                    };
                                    ui.ctx().copy_text(copied);
                                    ui.close();
                                }
                                if ui.button("Copy field path").clicked() {
                                    ui.ctx().copy_text(row.path.clone());
                                    ui.close();
                                }
                            });
                        });
                    });
                });
        });

    if sort_changed {
        ui.data_mut(|data| data.insert_temp(sort_id, sort));
        ui.ctx().request_repaint();
    }
    if let Some(path) = toggled {
        if !expanded.remove(&path) {
            expanded.insert(path);
        }
        ui.data_mut(|data| data.insert_temp(paths_id, expanded));
        ui.ctx().request_repaint();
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
        capacity: u32,
    }

    #[derive(Facet)]
    struct SampleStorage {
        zebra: String,
        sku: NestedSku,
        alpha: u32,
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

    fn text_y(frame: &FullOutput, label: &str) -> Option<f32> {
        frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center().y)
                }
                _ => None,
            })
    }

    fn text_pos(frame: &FullOutput, label: &str) -> Option<Pos2> {
        frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
    }

    #[test]
    fn rich_inspector_renders_columns_types_compact_json_and_expands_recursively() {
        let sample = SampleStorage {
            zebra: "storage01".to_owned(),
            sku: NestedSku {
                name: "Standard_LRS".to_owned(),
                tier: "Standard".to_owned(),
                capacity: 2,
            },
            alpha: 7,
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
        let pretty = formatted_row(value, ReflectedObjectFormat::FacetPretty);
        assert!(pretty.contains("Standard_LRS"));
        assert!(!pretty.contains("super-secret-value"));
        let texts = all_texts(&collapsed);
        assert!(texts.iter().any(|t| t == "Field"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Data type"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Value"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "NestedSku"), "{texts:?}");
        assert!(
            texts
                .iter()
                .any(|t| t.contains(r#"{"name":"Standard_LRS","tier":"Standard","capacity":2}"#)),
            "{texts:?}"
        );
        assert!(texts.iter().any(|t| t == "Redacted"), "{texts:?}");
        assert!(
            !texts.iter().any(|t| t.contains("super-secret-value")),
            "sensitive field must never leak: {texts:?}"
        );
        assert!(!texts.iter().any(|t| t == "tier"), "{texts:?}");

        let collapsed_height = ReflectedObjectInspector::estimated_height(
            &ctx,
            inspector_id,
            value,
            ReflectedObjectFormat::Rich,
        );

        // Click the `▸` expander on `sku` to open nested rows recursively.
        let chevron = text_pos(&collapsed, "▸").expect("sku expander chevron");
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
        let expanded_height = ReflectedObjectInspector::estimated_height(
            &ctx,
            inspector_id,
            value,
            ReflectedObjectFormat::Rich,
        );
        assert!(
            expanded_height > collapsed_height,
            "expanded height {expanded_height} should exceed collapsed height {collapsed_height}"
        );

        // Verify JSON view also redacts sensitive fields.
        let json = value.redacted_json_pretty();
        assert!(json.contains("Standard_LRS"), "{json}");
        assert!(json.contains("<redacted>"), "{json}");
        assert!(!json.contains("super-secret-value"), "{json}");

        // Drag the first divider and verify the next column stays at its new position.
        let field = text_pos(&expanded, "Field").unwrap();
        let data_type = text_pos(&expanded, "Data type").unwrap();
        let divider = expanded
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::LineSegment { points: [a, b], .. }
                    if a.x == b.x && a.x > field.x && a.x < data_type.x =>
                {
                    Some(Pos2::new(a.x, field.y))
                }
                _ => None,
            })
            .expect("field resize handle");
        let end = divider + Vec2::new(45.0, 0.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(vec![Event::PointerMoved(divider), button(divider, true)]);
        draw(vec![Event::PointerMoved(end)]);
        draw(vec![button(end, false)]);
        let resized = draw(vec![]);
        assert!(text_pos(&resized, "Data type").unwrap().x > data_type.x + 30.0);
    }

    #[test]
    fn rich_inspector_sorts_siblings_recursively_while_keeping_children_under_parent() {
        let sample = SampleStorage {
            zebra: "storage01".to_owned(),
            sku: NestedSku {
                name: "Standard_LRS".to_owned(),
                tier: "Standard".to_owned(),
                capacity: 2,
            },
            alpha: 7,
            access_key: "super-secret-value".to_owned(),
        };
        let value = ReflectedValue::new(&sample);
        let ctx = Context::default();
        let inspector_id = Id::new("sort-inspector");
        ctx.data_mut(|data| {
            data.insert_temp(
                ReflectedObjectInspector::expanded_paths_id(inspector_id),
                HashSet::from(["sku".to_owned()]),
            );
        });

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
                        320.0,
                    );
                },
            );
            output.textures_delta.clear();
            output
        };
        let click = |label: &str| {
            let frame = draw(vec![]);
            let pos = text_pos(&frame, label)
                .unwrap_or_else(|| panic!("missing {label:?} in {:?}", all_texts(&frame)));
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            draw(vec![])
        };

        // Default declaration order: zebra before sku (and its children) before alpha.
        let initial = draw(vec![]);
        assert!(text_y(&initial, "zebra").unwrap() < text_y(&initial, "sku").unwrap());
        assert!(text_y(&initial, "sku").unwrap() < text_y(&initial, "alpha").unwrap());

        // Click "Field" header -> ascending: access_key < alpha < sku < capacity < name < tier < zebra.
        let asc = click("Field");
        assert!(all_texts(&asc).iter().any(|t| t == "Field ↑"));
        assert!(text_y(&asc, "access_key").unwrap() < text_y(&asc, "alpha").unwrap());
        assert!(text_y(&asc, "alpha").unwrap() < text_y(&asc, "sku").unwrap());
        assert!(text_y(&asc, "sku").unwrap() < text_y(&asc, "capacity").unwrap());
        assert!(text_y(&asc, "capacity").unwrap() < text_y(&asc, "name").unwrap());
        assert!(text_y(&asc, "name").unwrap() < text_y(&asc, "tier").unwrap());
        assert!(text_y(&asc, "tier").unwrap() < text_y(&asc, "zebra").unwrap());

        // Click "Field ↑" again -> descending: zebra < sku < tier < name < capacity < alpha < access_key.
        let desc = click("Field ↑");
        assert!(all_texts(&desc).iter().any(|t| t == "Field ↓"));
        assert!(text_y(&desc, "zebra").unwrap() < text_y(&desc, "sku").unwrap());
        assert!(text_y(&desc, "sku").unwrap() < text_y(&desc, "tier").unwrap());
        assert!(text_y(&desc, "tier").unwrap() < text_y(&desc, "name").unwrap());
        assert!(text_y(&desc, "name").unwrap() < text_y(&desc, "capacity").unwrap());
        assert!(text_y(&desc, "capacity").unwrap() < text_y(&desc, "alpha").unwrap());

        // Click "Field ↓" third time -> restores declaration order.
        let reset = click("Field ↓");
        assert!(all_texts(&reset).iter().any(|t| t == "Field"));
        assert!(text_y(&reset, "zebra").unwrap() < text_y(&reset, "alpha").unwrap());

        // Click "Data type" -> sorts by Data type (NestedSku < String < u32).
        let by_type = click("Data type");
        assert!(all_texts(&by_type).iter().any(|t| t == "Data type ↑"));
        assert!(text_y(&by_type, "sku").unwrap() < text_y(&by_type, "zebra").unwrap());
        assert!(text_y(&by_type, "zebra").unwrap() < text_y(&by_type, "alpha").unwrap());

        // Click "Value" -> sorts by Value while keeping sku children beneath sku.
        let by_value = click("Value");
        assert!(all_texts(&by_value).iter().any(|t| t == "Value ↑"));
        assert!(text_y(&by_value, "sku").unwrap() < text_y(&by_value, "tier").unwrap());
    }

    #[test]
    fn rich_inspector_filters_nested_fields_with_ancestor_context_and_never_matches_secrets() {
        let sample = SampleStorage {
            zebra: "storage01".to_owned(),
            sku: NestedSku {
                name: "Standard_LRS".to_owned(),
                tier: "Standard".to_owned(),
                capacity: 2,
            },
            alpha: 7,
            access_key: "super-secret-value".to_owned(),
        };
        let value = ReflectedValue::new(&sample);
        let ctx = Context::default();
        let inspector_id = Id::new("filter-inspector");

        let draw_with_filter = |query: &str| {
            ctx.data_mut(|data| {
                data.insert_temp(
                    ReflectedObjectInspector::filter_id(inspector_id),
                    query.to_owned(),
                );
            });
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 420.0))),
                    ..Default::default()
                },
                |ui| {
                    ReflectedObjectInspector::show_body(
                        ui,
                        inspector_id,
                        value,
                        ReflectedObjectFormat::Rich,
                        320.0,
                    );
                },
            );
            output.textures_delta.clear();
            output
        };

        // Filtering for nested value auto-reveals ancestor `sku` and matching child `name`, hiding unrelated siblings.
        let filtered = draw_with_filter("Standard_LRS");
        let texts = all_texts(&filtered);
        assert!(texts.iter().any(|t| t == "sku"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "name"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Standard_LRS"), "{texts:?}");
        assert!(!texts.iter().any(|t| t == "zebra"), "{texts:?}");
        assert!(!texts.iter().any(|t| t == "alpha"), "{texts:?}");

        // Filtering for a redacted secret value matches zero fields.
        let secret_search = draw_with_filter("super-secret-value");
        let secret_texts = all_texts(&secret_search);
        assert!(
            secret_texts
                .iter()
                .any(|t| t == "No fields match the filter."),
            "{secret_texts:?}"
        );
        assert!(!secret_texts.iter().any(|t| t == "access_key"));

        // Estimated height shrinks deterministically when a filter narrows visible rows.
        let unfiltered_height = {
            ctx.data_mut(|data| {
                data.remove::<String>(ReflectedObjectInspector::filter_id(inspector_id));
                data.insert_temp(
                    ReflectedObjectInspector::expanded_paths_id(inspector_id),
                    HashSet::from(["sku".to_owned()]),
                );
            });
            ReflectedObjectInspector::estimated_height(
                &ctx,
                inspector_id,
                value,
                ReflectedObjectFormat::Rich,
            )
        };
        ctx.data_mut(|data| {
            data.insert_temp(
                ReflectedObjectInspector::filter_id(inspector_id),
                "zebra".to_owned(),
            );
        });
        let filtered_height = ReflectedObjectInspector::estimated_height(
            &ctx,
            inspector_id,
            value,
            ReflectedObjectFormat::Rich,
        );
        assert!(
            filtered_height < unfiltered_height,
            "filtered height {filtered_height} should be smaller than expanded height {unfiltered_height}"
        );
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
            ReflectedObjectFormat::FacetPretty,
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
