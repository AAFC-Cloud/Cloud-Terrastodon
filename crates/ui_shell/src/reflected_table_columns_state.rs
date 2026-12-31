use crate::portal_filter_chip::portal_filter_chip;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_column_preference::ReflectedTableColumnPreference;
use crate::reflected_table_column_widths::ReflectedTableColumnWidths;
use crate::reflected_value_kind::ReflectedValueKind;
use crate::reflected_value_presentation::ReflectedValuePresentation;
use crate::reflected_value_presentation_descriptor::ReflectedValuePresentationDescriptor;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_checkbox::ShellCheckbox;
use eframe::egui::Align;
use eframe::egui::Color32;
use eframe::egui::Context;
use eframe::egui::CursorIcon;
use eframe::egui::Id;
use eframe::egui::Layout;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use facet::Facet;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ColumnDragPayload {
    table_id: Id,
    key: String,
}

/// Persisted column visibility, ordering, and per-column presentation overrides
/// for a [`crate::reflected_table::ReflectedTable`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Facet)]
pub struct ReflectedTableColumnsState {
    pub columns: Vec<ReflectedTableColumnPreference>,
}

impl ReflectedTableColumnsState {
    fn storage_id(table_id: Id) -> Id {
        Id::new(("reflected-table-columns-v1", table_id))
    }

    fn cache_id(table_id: Id) -> Id {
        Id::new(("reflected-table-columns-cache-v1", table_id))
    }

    /// Load persisted column preferences for `table_id`, cached in egui temp memory.
    #[must_use]
    pub fn load(ctx: &Context, table_id: Id) -> Self {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            if let Some(cached) = data.get_temp::<Self>(cache_id) {
                return cached;
            }
            let decoded = data
                .get_persisted::<String>(storage_id)
                .and_then(|text| match facet_json::from_str::<Self>(&text) {
                    Ok(state) => Some(state),
                    Err(error) => {
                        tracing::warn!(%error, "Cannot restore reflected table column preferences");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(cache_id, decoded.clone());
            decoded
        })
    }

    /// Persist column preferences so ordering, visibility, and presentations survive restarts.
    pub fn save(ctx: &Context, table_id: Id, state: &Self) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.insert_temp(cache_id, state.clone());
            match facet_json::to_string(state) {
                Ok(text) => data.insert_persisted(storage_id, text),
                Err(error) => {
                    tracing::warn!(%error, "Cannot save reflected table column preferences");
                }
            }
        });
        ctx.request_repaint();
    }

    /// Remove persisted column overrides so the table reverts to its declared column defaults.
    pub fn reset(ctx: &Context, table_id: Id) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.remove::<Self>(cache_id);
            data.remove::<String>(storage_id);
        });
        ctx.request_repaint();
    }

    /// Build the default preference order directly from `columns`.
    #[must_use]
    pub fn defaults_for<O>(
        columns: &[ReflectedTableColumn<O>],
    ) -> Vec<ReflectedTableColumnPreference> {
        let mut prefs: Vec<_> = columns
            .iter()
            .enumerate()
            .map(|(index, column)| ReflectedTableColumnPreference {
                key: unique_column_key(columns, index),
                visible: column.default_visible,
                presentation: ReflectedValuePresentation::Auto,
            })
            .collect();
        if !prefs.is_empty() && !prefs.iter().any(|pref| pref.visible) {
            prefs[0].visible = true;
        }
        prefs
    }

    /// Reconcile saved preferences against the table's current declared columns,
    /// preserving saved order/visibility/presentation while adding newly introduced columns
    /// and guaranteeing at least one visible column.
    #[must_use]
    pub fn reconcile<O>(
        &self,
        columns: &[ReflectedTableColumn<O>],
    ) -> Vec<ReflectedTableColumnPreference> {
        let defaults = Self::defaults_for(columns);
        if self.columns.is_empty() {
            return defaults;
        }
        let valid_keys: HashSet<&str> = defaults.iter().map(|pref| pref.key.as_str()).collect();
        let mut seen = HashSet::with_capacity(defaults.len());
        let mut resolved = Vec::with_capacity(defaults.len());
        for saved in &self.columns {
            if valid_keys.contains(saved.key.as_str()) && seen.insert(saved.key.clone()) {
                resolved.push(saved.clone());
            }
        }
        for fallback in defaults {
            if seen.insert(fallback.key.clone()) {
                resolved.push(fallback);
            }
        }
        if !resolved.is_empty() && !resolved.iter().any(|pref| pref.visible) {
            resolved[0].visible = true;
        }
        resolved
    }

    /// Move the column identified by `source_key` immediately before or after
    /// `target_key`, preserving hidden columns and presentations. Returns `true`
    /// when the ordering changed.
    pub fn reorder_column(
        prefs: &mut Vec<ReflectedTableColumnPreference>,
        source_key: &str,
        target_key: &str,
        before: bool,
    ) -> bool {
        if source_key == target_key {
            return false;
        }
        let Some(from) = prefs.iter().position(|pref| pref.key == source_key) else {
            return false;
        };
        let original = prefs.clone();
        let item = prefs.remove(from);
        if let Some(target_idx) = prefs.iter().position(|pref| pref.key == target_key) {
            let insert_at = (target_idx + usize::from(!before)).min(prefs.len());
            prefs.insert(insert_at, item);
            *prefs != original
        } else {
            prefs.insert(from.min(prefs.len()), item);
            false
        }
    }

    /// Return ordered `(source_column_index, resolved_preference)` entries for visible columns.
    #[must_use]
    pub fn visible_entries<O>(
        prefs: &[ReflectedTableColumnPreference],
        columns: &[ReflectedTableColumn<O>],
    ) -> Vec<(usize, ReflectedTableColumnPreference)> {
        prefs
            .iter()
            .filter(|pref| pref.visible)
            .filter_map(|pref| {
                let source_index = (0..columns.len())
                    .find(|&index| unique_column_key(columns, index) == pref.key)?;
                Some((source_index, pref.clone()))
            })
            .collect()
    }

    /// Render the `Columns` management chip and popup near `Group by`.
    ///
    /// Returns `(reconciled_preferences, changed)`.
    pub fn show_controls<O>(
        ui: &mut Ui,
        table_id: Id,
        columns: &[ReflectedTableColumn<O>],
        sample_kinds: &[ReflectedValueKind],
    ) -> (Vec<ReflectedTableColumnPreference>, bool) {
        Self::show_controls_with_custom(ui, table_id, columns, sample_kinds, &[])
    }

    /// Render the `Columns` management chip and popup near `Group by`, surfacing
    /// any registered custom presentations per column.
    ///
    /// Returns `(reconciled_preferences, changed)`.
    pub fn show_controls_with_custom<O>(
        ui: &mut Ui,
        table_id: Id,
        columns: &[ReflectedTableColumn<O>],
        sample_kinds: &[ReflectedValueKind],
        custom_presentations: &[Vec<ReflectedValuePresentationDescriptor>],
    ) -> (Vec<ReflectedTableColumnPreference>, bool) {
        let saved = Self::load(ui.ctx(), table_id);
        let mut prefs = saved.reconcile(columns);
        let mut widths = ReflectedTableColumnWidths::load(ui.ctx(), table_id);
        let defaults = Self::defaults_for(columns);
        let visible_count = prefs.iter().filter(|pref| pref.visible).count();
        let total = prefs.len();
        let customized = prefs != defaults || widths.has_overrides();
        let chip_label = if visible_count == total {
            if customized {
                "Columns · Custom".to_owned()
            } else {
                "Columns".to_owned()
            }
        } else {
            format!("Columns · {visible_count}/{total}")
        };

        let mut changed = false;
        let mut widths_changed = false;
        let mut reset_requested = false;
        ui.push_id(table_id.with("manage-columns"), |ui| {
            portal_filter_chip(ui, chip_label, |ui| {
                ui.set_min_width(360.0);
                ui.horizontal(|ui| {
                    ui.strong("Manage columns");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(customized, eframe::egui::Button::new("Reset").small())
                            .tooltip_above("Restore default order, visibility, widths, and formats")
                            .clicked()
                        {
                            reset_requested = true;
                        }
                        if visible_count < total
                            && ui
                                .small_button("Show all")
                                .tooltip_above("Make every column visible")
                                .clicked()
                        {
                            for pref in &mut prefs {
                                pref.visible = true;
                            }
                            changed = true;
                        }
                    });
                });
                ui.weak("Toggle visibility, drag headers or arrows to reorder, and pick a format.");
                ui.separator();

                let mut move_action: Option<(usize, usize)> = None;
                let drag_reorder = show_column_rows(
                    ui,
                    table_id,
                    columns,
                    sample_kinds,
                    custom_presentations,
                    &mut prefs,
                    &mut widths,
                    visible_count,
                    &mut changed,
                    &mut widths_changed,
                    &mut move_action,
                );
                if let Some((from, to)) = move_action
                    && from < prefs.len()
                    && to < prefs.len()
                    && from != to
                {
                    prefs.swap(from, to);
                    changed = true;
                }
                if let Some((source_key, target_key, before)) = drag_reorder {
                    changed |= Self::reorder_column(&mut prefs, &source_key, &target_key, before);
                }
            });
        });

        if reset_requested {
            Self::reset(ui.ctx(), table_id);
            ReflectedTableColumnWidths::reset(ui.ctx(), table_id);
            return (defaults, true);
        }
        if widths_changed {
            ReflectedTableColumnWidths::save(ui.ctx(), table_id, &widths);
        }
        if changed {
            Self::save(
                ui.ctx(),
                table_id,
                &Self {
                    columns: prefs.clone(),
                },
            );
        }
        (prefs, changed || widths_changed)
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Renders the scrollable column-manager rows with drag-and-drop and presentation controls"
)]
fn show_column_rows<O>(
    ui: &mut Ui,
    table_id: Id,
    columns: &[ReflectedTableColumn<O>],
    sample_kinds: &[ReflectedValueKind],
    custom_presentations: &[Vec<ReflectedValuePresentationDescriptor>],
    prefs: &mut [ReflectedTableColumnPreference],
    widths: &mut ReflectedTableColumnWidths,
    visible_count: usize,
    changed: &mut bool,
    widths_changed: &mut bool,
    move_action: &mut Option<(usize, usize)>,
) -> Option<(String, String, bool)> {
    let mut drag_reorder = None;
    let total = prefs.len();
    ScrollArea::vertical()
        .id_salt(table_id.with("manage-columns-list"))
        .max_height(320.0)
        .show(ui, |ui| {
            for (index, pref) in prefs.iter_mut().enumerate() {
                let key = pref.key.clone();
                let Some(source_index) =
                    (0..columns.len()).find(|&idx| unique_column_key(columns, idx) == key)
                else {
                    continue;
                };
                let column = &columns[source_index];
                let kind = sample_kinds
                    .get(source_index)
                    .copied()
                    .unwrap_or(ReflectedValueKind::Other);
                let custom = custom_presentations
                    .get(source_index)
                    .map_or(&[][..], Vec::as_slice);
                let row_response = ui
                    .push_id(&key, |ui| {
                        ui.horizontal(|ui| {
                            let (handle_rect, handle) =
                                ui.allocate_exact_size(Vec2::new(18.0, 22.0), Sense::drag());
                            ui.painter().text(
                                handle_rect.center(),
                                eframe::egui::Align2::CENTER_CENTER,
                                "⋮⋮",
                                eframe::egui::FontId::proportional(13.0),
                                ui.visuals().weak_text_color(),
                            );
                            let handle = handle
                                .on_hover_cursor(CursorIcon::Grab)
                                .tooltip_above("Drag to reorder column");
                            if handle.drag_started() {
                                handle.dnd_set_drag_payload(ColumnDragPayload {
                                    table_id,
                                    key: key.clone(),
                                });
                            }
                            if handle.dragged() {
                                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                            }

                            if ui
                                .add_enabled(index > 0, eframe::egui::Button::new("↑").small())
                                .tooltip_above("Move column left")
                                .clicked()
                            {
                                *move_action = Some((index, index - 1));
                            }
                            if ui
                                .add_enabled(
                                    index + 1 < total,
                                    eframe::egui::Button::new("↓").small(),
                                )
                                .tooltip_above("Move column right")
                                .clicked()
                            {
                                *move_action = Some((index, index + 1));
                            }

                            let is_last_visible = pref.visible && visible_count <= 1;
                            let mut visible = pref.visible;
                            let check = ui
                                .add_enabled(
                                    !is_last_visible,
                                    ShellCheckbox::new(&mut visible, column.label.as_ref()),
                                )
                                .tooltip_above(if is_last_visible {
                                    "At least one column must stay visible"
                                } else {
                                    "Show or hide this column"
                                });
                            if check.changed() {
                                pref.visible = visible;
                                *changed = true;
                            }
                            if pref.visible
                                && widths.is_key_collapsed(&key)
                                && ui
                                    .small_button("Expand")
                                    .tooltip_above("Restore this column from 0 width")
                                    .clicked()
                            {
                                *widths_changed |= widths.restore_key(&key);
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let options = ReflectedValuePresentation::options_with_custom(
                                    kind,
                                    &column.default_presentation,
                                    custom,
                                );
                                let selected_text = pref.presentation.selected_label_with_custom(
                                    &column.default_presentation,
                                    custom,
                                );
                                ui.push_id(("col-format", &key), |ui| {
                                    ui.menu_button(selected_text, |ui| {
                                        for option in options {
                                            let label = option.selected_label_with_custom(
                                                &column.default_presentation,
                                                custom,
                                            );
                                            if ui
                                                .selectable_value(
                                                    &mut pref.presentation,
                                                    option,
                                                    label,
                                                )
                                                .changed()
                                            {
                                                *changed = true;
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                            });
                        });
                    })
                    .response;

                if let Some(payload) = row_response.dnd_hover_payload::<ColumnDragPayload>()
                    && payload.table_id == table_id
                    && payload.key != key
                    && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
                {
                    let before = pointer.y < row_response.rect.center().y;
                    let y = if before {
                        row_response.rect.top()
                    } else {
                        row_response.rect.bottom()
                    };
                    ui.painter().hline(
                        row_response.rect.x_range(),
                        y,
                        Stroke::new(2.0, Color32::from_rgb(0, 120, 212)),
                    );
                    if row_response
                        .dnd_release_payload::<ColumnDragPayload>()
                        .is_some()
                    {
                        drag_reorder = Some((payload.key.clone(), key, before));
                    }
                }
            }
        });
    drag_reorder
}

/// Return a stable unique key for `columns[index]`.
///
/// Uses `column.key()` directly when unique; disambiguates duplicate field projections
/// with their ordinal so reordering and persistence remain deterministic.
#[must_use]
pub fn unique_column_key<O>(columns: &[ReflectedTableColumn<O>], index: usize) -> String {
    let base = columns[index].key();
    let duplicates_before = columns[..index]
        .iter()
        .filter(|other| other.key() == base)
        .count();
    if duplicates_before == 0 {
        base.to_owned()
    } else {
        format!("{base}#{duplicates_before}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_preserves_saved_order_hides_and_appends_new_columns() {
        let columns = [
            ReflectedTableColumn::<()>::new("Status", "status"),
            ReflectedTableColumn::new("Operation", "operation"),
            ReflectedTableColumn::new("Finished", "finished_at")
                .with_key("finished_delta")
                .with_presentation(ReflectedValuePresentation::RelativeTime),
            ReflectedTableColumn::new("Timestamp", "finished_at")
                .with_key("finished_timestamp")
                .with_presentation(ReflectedValuePresentation::LocalDateTime),
            ReflectedTableColumn::new("Started", "started_at").hidden_by_default(),
        ];
        let saved = ReflectedTableColumnsState {
            columns: vec![
                ReflectedTableColumnPreference {
                    key: "finished_timestamp".to_owned(),
                    visible: true,
                    presentation: ReflectedValuePresentation::UtcDateTime,
                },
                ReflectedTableColumnPreference {
                    key: "stale_removed".to_owned(),
                    visible: true,
                    presentation: ReflectedValuePresentation::Default,
                },
                ReflectedTableColumnPreference {
                    key: "status".to_owned(),
                    visible: false,
                    presentation: ReflectedValuePresentation::Auto,
                },
            ],
        };
        let reconciled = saved.reconcile(&columns);
        let keys: Vec<_> = reconciled.iter().map(|pref| pref.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "finished_timestamp",
                "status",
                "operation",
                "finished_delta",
                "started_at",
            ]
        );
        assert_eq!(
            reconciled[0].presentation,
            ReflectedValuePresentation::UtcDateTime
        );
        assert!(!reconciled[1].visible);
        assert!(reconciled[2].visible);
        assert!(reconciled[3].visible);
        assert!(!reconciled[4].visible);
    }

    #[test]
    fn column_preferences_persist_across_cache_invalidation() {
        let ctx = Context::default();
        let table_id = Id::new("persisted-columns-test");
        let expected = ReflectedTableColumnsState {
            columns: vec![
                ReflectedTableColumnPreference {
                    key: "b".to_owned(),
                    visible: true,
                    presentation: ReflectedValuePresentation::LocalDateTime,
                },
                ReflectedTableColumnPreference {
                    key: "a".to_owned(),
                    visible: false,
                    presentation: ReflectedValuePresentation::Auto,
                },
            ],
        };
        ReflectedTableColumnsState::save(&ctx, table_id, &expected);
        // Drop temp cache to verify decoding from persisted egui storage.
        ctx.data_mut(|data| {
            data.remove::<ReflectedTableColumnsState>(ReflectedTableColumnsState::cache_id(
                table_id,
            ));
        });
        assert_eq!(ReflectedTableColumnsState::load(&ctx, table_id), expected);
    }

    #[test]
    fn legacy_persisted_column_json_decodes_cleanly_alongside_custom_presentations()
    -> eyre::Result<()> {
        let legacy_json = r#"{"columns":[{"key":"finished_at","visible":true,"presentation":"LocalDateTime"},{"key":"name","visible":false,"presentation":"Auto"}]}"#;
        let decoded: ReflectedTableColumnsState = facet_json::from_str(legacy_json)?;
        assert_eq!(decoded.columns.len(), 2);
        assert_eq!(
            decoded.columns[0].presentation,
            ReflectedValuePresentation::LocalDateTime
        );
        assert_eq!(
            decoded.columns[1].presentation,
            ReflectedValuePresentation::Auto
        );

        let custom_state = ReflectedTableColumnsState {
            columns: vec![ReflectedTableColumnPreference {
                key: "id".to_owned(),
                visible: true,
                presentation: ReflectedValuePresentation::Custom(
                    "azure.resource_group.subscription_id".to_owned(),
                ),
            }],
        };
        let encoded = facet_json::to_string(&custom_state)?;
        let decoded_custom: ReflectedTableColumnsState = facet_json::from_str(&encoded)?;
        assert_eq!(decoded_custom, custom_state);
        Ok(())
    }
}
