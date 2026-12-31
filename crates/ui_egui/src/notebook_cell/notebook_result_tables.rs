use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_output_table::ReflectedOutputTable;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::stream_arrival::StreamArrival;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use facet::Def;
use facet_reflect::Peek;
use facet_reflect::PeekListLike;

/// Partition only the rich presentation. The stream and explicit text/tree
/// presentations retain their original order and wrapper types.
#[derive(Default)]
pub(super) struct NotebookResultTables<'a> {
    successes: Vec<(usize, Peek<'a, 'static>)>,
    errors: Vec<(usize, Peek<'a, 'static>)>,
    demo_mode: bool,
}

impl<'a> NotebookResultTables<'a> {
    pub(super) fn split(rows: PeekListLike<'a, 'static>, demo_mode: bool) -> Option<Self> {
        if !matches!(rows.def().t().def, Def::Result(_) | Def::DynamicValue(_)) {
            return None;
        }
        let mut tables = Self {
            demo_mode,
            ..Self::default()
        };
        for (index, row) in rows.iter().enumerate() {
            if let Ok(result) = row.into_result() {
                if let Some(ok) = result.ok() {
                    tables.successes.push((index, ok));
                } else {
                    tables.errors.push((index, result.err()?));
                }
            } else {
                let dynamic = row.into_dynamic_value().ok()?;
                if dynamic.object_len() != Some(1) {
                    return None;
                }
                if let Some(ok) = dynamic.object_get("Ok") {
                    tables.successes.push((index, ok));
                } else {
                    tables.errors.push((index, dynamic.object_get("Err")?));
                }
            }
        }
        Some(tables)
    }

    pub(super) fn show(
        mut self,
        ui: &mut Ui,
        height: f32,
        arrivals: &[StreamArrival],
    ) -> Option<PortalTabOpen> {
        let both = !self.successes.is_empty() && !self.errors.is_empty();
        let height = if both {
            (height / 2.0).max(110.0)
        } else {
            height
        };
        let mut navigation = None;
        for (label, payloads) in [
            ("Successful", std::mem::take(&mut self.successes)),
            ("Errors", std::mem::take(&mut self.errors)),
        ] {
            let clicked = ui
                .push_id(label, |ui| {
                    ui.strong(format!("{label} · {}", payloads.len()));
                    let first = payloads.first()?.1;
                    let mut columns = if matches!(first.shape().def, Def::DynamicValue(_)) {
                        Vec::new()
                    } else {
                        ReflectedOutputTable::columns(first.shape())
                    };
                    if columns.is_empty() {
                        columns = ReflectedOutputTable::columns_for_dynamic_rows(
                            payloads.iter().map(|(_, value)| *value),
                        );
                    }
                    if columns.is_empty() {
                        columns.push(ReflectedTableColumn::new("Value", "").groupable());
                    }
                    StreamArrival::prepend_columns(&mut columns, arrivals);
                    ReflectedTable::new(ui.make_persistent_id("results"), &columns)
                        .without_selection()
                        .with_row_expansion_controls()
                        .with_object_inspector()
                        .show_inline_rows(
                            ui,
                            height,
                            payloads.len(),
                            |index| {
                                payloads.get(index).copied().map(|(original, value)| {
                                    ReflectedValue::from_peek(value)
                                        .with_arrival(arrivals.get(original))
                                })
                            },
                            Some(&mut self),
                        )
                })
                .inner;
            navigation = navigation.or(clicked);
        }
        navigation
    }
}

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for NotebookResultTables<'_> {
    fn height(&self, _: ReflectedValue<'row>) -> f32 {
        180.0
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        row.show_preview(ui, ScrollArea::both().max_height(height), self.demo_mode);
        None
    }

    fn inspectable_value(&self, row: ReflectedValue<'row>) -> Option<ReflectedValue<'row>> {
        (!self.demo_mode).then_some(row)
    }

    fn has_custom_summary(&self) -> bool {
        self.demo_mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::vec2;
    use facet_value::Value;

    #[test]
    fn stream_result_tables_keep_each_variants_order_and_raw_payload() {
        let items = vec![Ok("first".to_owned()), Err(42_u32), Ok("second".to_owned())];
        let rows = Peek::new(&items).into_list_like().unwrap();
        let tables = NotebookResultTables::split(rows, false).unwrap();
        assert_eq!(tables.successes[1].0, 2);
        assert_eq!(tables.errors[0].0, 1);
        assert_eq!(tables.successes[0].1.as_str(), Some("first"));
        assert_eq!(tables.successes[1].1.as_str(), Some("second"));
        assert_eq!(tables.errors[0].1.get::<u32>().unwrap(), &42);
        assert_eq!(
            rows.get(1)
                .unwrap()
                .into_result()
                .unwrap()
                .err()
                .unwrap()
                .get::<u32>()
                .unwrap(),
            &42
        );
    }

    #[test]
    fn dynamic_result_tables_discover_actual_keys_and_expand_into_object_inspector()
    -> eyre::Result<()> {
        let items: Vec<Value> = facet_json::from_str(
            r#"[
                {"Ok":{"tenantId":"00000000-0000-4000-8000-000000000001","sku":{"name":"Standard_B2s","tier":"Standard"}}},
                {"Err":{"diagnostic_code":"E_OFFLINE","retry_after_s":15}}
            ]"#,
        )?;
        let rows = Peek::new(&items).into_list_like().unwrap();
        let ctx = Context::default();
        let draw = |events| {
            let mut frame = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 520.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let tables = NotebookResultTables::split(rows, false).unwrap();
                    tables.show(ui, 460.0, &[]);
                },
            );
            frame.textures_delta.clear();
            frame
        };
        let texts = |frame: &FullOutput| -> Vec<String> {
            frame
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        };

        let collapsed = draw(vec![]);
        let collapsed_texts = texts(&collapsed);
        assert!(
            collapsed_texts.iter().any(|t| t.starts_with("TenantId")),
            "{collapsed_texts:?}"
        );
        assert!(
            collapsed_texts.iter().any(|t| t.starts_with("Sku")),
            "{collapsed_texts:?}"
        );
        assert!(
            collapsed_texts
                .iter()
                .any(|t| t.starts_with("Diagnostic code")),
            "{collapsed_texts:?}"
        );
        assert!(
            collapsed_texts
                .iter()
                .any(|t| t.contains(r#"{"name":"Standard_B2s","tier":"Standard"}"#)),
            "{collapsed_texts:?}"
        );
        assert!(!collapsed_texts.iter().any(|t| t == "2 fields"));

        // Click the first row's `▸` chevron to expand into ReflectedObjectInspector (Rich mode).
        let chevron = collapsed
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == "▸" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("row expand chevron");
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
        let expanded_texts = texts(&expanded);
        assert!(
            expanded_texts.iter().any(|t| t == "Field"),
            "{expanded_texts:?}"
        );
        assert!(
            expanded_texts.iter().any(|t| t == "Data type"),
            "{expanded_texts:?}"
        );
        assert!(
            expanded_texts.iter().any(|t| t == "Rich"),
            "{expanded_texts:?}"
        );
        assert!(
            expanded_texts.iter().any(|t| t == "JSON"),
            "{expanded_texts:?}"
        );
        Ok(())
    }
}
