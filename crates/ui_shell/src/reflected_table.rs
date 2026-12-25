use crate::inventory_table::show_inventory_footer;
use crate::inventory_table::show_inventory_table;
use crate::portal_filter_chip::portal_filter_chip;
use crate::portal_search::portal_search_with_id;
use crate::reflected_object_format::ReflectedObjectFormat;
use crate::reflected_object_inspector::ReflectedObjectInspector;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_columns_state::ReflectedTableColumnsState;
use crate::reflected_table_group::ReflectedTableGroup;
use crate::reflected_table_group_heading::ReflectedTableGroupHeading;
use crate::reflected_table_link::ReflectedTableLink;
use crate::reflected_table_object_details::ReflectedTableObjectDetails;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_table_rows::ReflectedTableRows;
use crate::reflected_table_semantics::ReflectedTableSemantics;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value_kind::ReflectedValueKind;
use crate::reflected_value_presentation::ReflectedValuePresentation;
use crate::reflected_value_presentation_descriptor::ReflectedValuePresentationDescriptor;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_icon::ShellIcon;
use crate::table_filter::TableFilter;
use crate::table_row_background::TableRowBackground;
use eframe::egui::Align;
use eframe::egui::AsId;
use eframe::egui::Button;
use eframe::egui::Checkbox;
use eframe::egui::CornerRadius;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::ImageSource;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use egui_extras::Column;
use egui_extras::TableRow;
use facet::Def;
use facet::Facet;
use facet::Shape;
use facet::Type;
use facet::UserType;
use facet_reflect::PeekListLike;
use jiff::Timestamp;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

const DETAIL_FORMAT_BAR_HEIGHT: f32 = 26.0;

type InlineTableOrder = (
    usize,
    Vec<TableFilter>,
    String,
    Option<&'static str>,
    Arc<ReflectedTableRows>,
);

/// A virtualized table whose columns read display values, filters, groups, sorts,
/// and typed links through Facet reflection.
pub struct ReflectedTable<
    'a,
    O: ReflectedTableLink = (),
    S = <O as ReflectedTableLink>::DefaultSemantics,
> {
    id: Id,
    columns: &'a [ReflectedTableColumn<O>],
    semantics: S,
    initial_sort: ReflectedTableSort,
    initial_grouping: Option<&'static str>,
    selection_enabled: bool,
    row_expansion_controls: bool,
    object_inspector: bool,
    result_count: bool,
    status: Option<&'a str>,
    search_hint: &'static str,
    inline_height: Option<f32>,
    scope_link: Option<&'a dyn Fn(O) -> O>,
}

impl<'a, O: ReflectedTableLink> ReflectedTable<'a, O, O::DefaultSemantics> {
    #[must_use]
    pub fn new(id: impl AsId, columns: &'a [ReflectedTableColumn<O>]) -> Self {
        Self::with_semantics(id, columns, O::DefaultSemantics::default())
    }
}

impl<'a, O: ReflectedTableLink, S: ReflectedTableSemantics<O>> ReflectedTable<'a, O, S> {
    #[must_use]
    pub fn with_semantics(
        id: impl AsId,
        columns: &'a [ReflectedTableColumn<O>],
        semantics: S,
    ) -> Self {
        Self {
            id: Id::new(id),
            columns,
            semantics,
            initial_sort: ReflectedTableSort::INITIAL,
            initial_grouping: None,
            selection_enabled: true,
            row_expansion_controls: false,
            object_inspector: false,
            result_count: false,
            status: None,
            search_hint: "Search results",
            inline_height: None,
            scope_link: None,
        }
    }

    /// Transform emitted row links before choosing how to open them.
    #[must_use]
    pub fn scope_links(mut self, scope: &'a dyn Fn(O) -> O) -> Self {
        self.scope_link = Some(scope);
        self
    }

    /// Set a default sort field without overriding a user's saved column choice.
    #[must_use]
    pub fn initially_sorted_by(mut self, field: &str) -> Self {
        if let Some(column) = self.columns.iter().position(|column| column.field == field) {
            self.initial_sort.column = column;
        }
        self
    }

    #[must_use]
    pub fn initially_descending(mut self) -> Self {
        self.initial_sort.descending = true;
        self
    }

    /// Select the initial Group by column, while preserving explicit user changes.
    #[must_use]
    pub fn initially_grouped_by(mut self, field: &'static str) -> Self {
        self.initial_grouping = Some(field);
        self
    }

    /// Hide the checkboxes and disable selection gestures. Existing checked rows still shade.
    #[must_use]
    pub fn without_selection(mut self) -> Self {
        self.selection_enabled = false;
        self
    }

    /// Show controls for opening and closing the details of all visible rows.
    #[must_use]
    pub fn with_row_expansion_controls(mut self) -> Self {
        self.row_expansion_controls = true;
        self
    }

    /// Enable built-in expandable row inspection (`Rich` recursive table-within-a-table and `JSON`)
    /// when no custom [`ReflectedTableRowDetails`] is supplied.
    #[must_use]
    pub fn with_object_inspector(mut self) -> Self {
        self.object_inspector = true;
        self
    }

    /// Show the filtered count and the total supplied to the explorable table.
    #[must_use]
    pub fn with_result_count(mut self) -> Self {
        self.result_count = true;
        self
    }

    /// Reserve the result footer and show the current loading or lookup progress there.
    #[must_use]
    pub fn with_status(mut self, status: Option<&'a str>) -> Self {
        self.result_count = true;
        self.status = status;
        self
    }

    #[must_use]
    pub fn with_search_hint(mut self, hint: &'static str) -> Self {
        self.search_hint = hint;
        self
    }

    /// Preserve row order for the immutable result identified by this table's ID.
    pub fn show_inline<'row>(
        self,
        ui: &mut Ui,
        height: f32,
        rows: PeekListLike<'row, 'static>,
    ) -> Option<O> {
        self.show_inline_rows(
            ui,
            height,
            rows.len(),
            |index| rows.get(index).map(ReflectedValue::from_peek),
            None,
        )
    }

    fn inline_order_id(&self, ui: &Ui) -> Id {
        ui.id().with(self.id).with("inline-order")
    }

    /// Refresh the visible rows when a source filter changes without changing
    /// the row count. Keep search, column filters, grouping and sort intact.
    pub fn reset_inline_order(&self, ui: &Ui) {
        let id = self.inline_order_id(ui);
        ui.data_mut(|data| data.remove::<InlineTableOrder>(id));
    }

    /// Explore borrowed rows whose collection is supplied by a Facet view.
    pub fn show_inline_rows<'row>(
        mut self,
        ui: &mut Ui,
        height: f32,
        total: usize,
        value_at: impl Fn(usize) -> Option<ReflectedValue<'row>>,
        details: Option<&mut dyn ReflectedTableRowDetails<'row, O>>,
    ) -> Option<O> {
        if self.columns.is_empty() {
            return None;
        }
        self.inline_height = Some(height);
        let (sample_kinds, custom_presentations) =
            self.sample_column_metadata(None, total.min(16), &value_at);
        let (search, grouping, filters) =
            self.show_exploration_controls(ui, &sample_kinds, &custom_presentations);
        let sort = self.sort(ui);
        let order_id = self.inline_order_id(ui);
        let order = ui
            .data(|data| data.get_temp::<InlineTableOrder>(order_id))
            .filter(
                |(previous_total, previous_filters, previous_search, previous_grouping, order)| {
                    *previous_total == total
                        && previous_filters == &filters
                        && previous_search == &search
                        && *previous_grouping == grouping
                        && order.sort == sort
                },
            )
            .map(|(_, _, _, _, order)| order)
            .unwrap_or_else(|| {
                let mut visible: Vec<_> = (0..total)
                    .filter_map(|index| value_at(index).map(|row| (index, row)))
                    .filter(|(_, row)| {
                        self.matches_reflected_search(*row, &search)
                            && filters
                                .iter()
                                .all(|filter| filter.matches_with(*row, &self.semantics))
                    })
                    .map(|(index, row)| (Id::new(index), (index, row)))
                    .collect();
                let shown = visible.len();
                let semantics = &self.semantics;
                let group = grouping
                    .and_then(|field| self.columns.iter().find(|column| column.field == field))
                    .map(|column| {
                        move |row: ReflectedValue<'row>| group_by_column(column, row, semantics)
                    });
                let headings = self.prepare_rows(
                    ui,
                    &mut visible,
                    sort,
                    group.as_ref().map(|group| group as &dyn Fn(_) -> _),
                    |(_, row)| *row,
                );
                let order = Arc::new(ReflectedTableRows {
                    sort,
                    indices: visible
                        .into_iter()
                        .map(|(id, (index, _))| (id, index))
                        .collect(),
                    headings,
                    shown,
                });
                ui.data_mut(|data| {
                    data.insert_temp(
                        order_id,
                        (total, filters, search, grouping, Arc::clone(&order)),
                    )
                });
                order
            });
        if self.row_expansion_controls && (details.is_some() || self.object_inspector) {
            self.show_row_expansion_controls(ui, &order.indices);
        }
        let (navigation, group_toggled) = self.draw_rows(
            ui,
            order.indices.len(),
            &|index| {
                let (id, index) = order.indices[index];
                (id, value_at(index))
            },
            &order.headings,
            &mut HashMap::new(),
            None,
            details,
        );
        if group_toggled {
            self.reset_inline_order(ui);
        }
        ui.weak(format!("Showing {} of {total} entries", order.shown));
        navigation
    }

    fn row_expansion_id(&self, ui: &Ui) -> Id {
        ui.id().with(self.id).with("expanded-rows")
    }

    fn show_row_expansion_controls(&self, ui: &mut Ui, rows: &[(Id, usize)]) {
        let expansion_id = self.row_expansion_id(ui);
        let (can_expand, can_collapse) = ui.data_mut(|data| {
            let expanded = data.get_temp_mut_or_default::<HashSet<Id>>(expansion_id);
            (
                rows.iter().any(|(id, _)| !expanded.contains(id)),
                !expanded.is_empty() && rows.iter().any(|(id, _)| expanded.contains(id)),
            )
        });
        ui.horizontal(|ui| {
            let expand = ui
                .add_enabled(can_expand, Button::new("+"))
                .tooltip_above("Expand matching rows")
                .clicked();
            let collapse = ui
                .add_enabled(can_collapse, Button::new("-"))
                .tooltip_above("Collapse matching rows")
                .clicked();
            if expand || collapse {
                ui.data_mut(|data| {
                    let expanded = data.get_temp_mut_or_default::<HashSet<Id>>(expansion_id);
                    if expand {
                        expanded.extend(rows.iter().map(|(id, _)| *id));
                    } else {
                        for (id, _) in rows {
                            expanded.remove(id);
                        }
                    }
                });
                ui.ctx().request_repaint();
            }
        });
    }

    /// Read the table's current text filter for an optional upstream lookup.
    #[must_use]
    pub fn search_text(&self, ui: &Ui) -> String {
        let search_id = ui.id().with(self.id).with("search");
        ui.data(|data| data.get_temp::<String>(search_id).unwrap_or_default())
    }

    fn hovered_row_storage_id(&self, ui: &Ui) -> Id {
        ui.id().with(self.id).with("hovered-row")
    }

    /// Return the row [`Id`] currently under the pointer in this table, if any.
    #[must_use]
    pub fn hovered_row_id(&self, ui: &Ui) -> Option<Id> {
        let storage_id = self.hovered_row_storage_id(ui);
        ui.data(|data| data.get_temp::<Id>(storage_id))
    }

    pub fn reset_selection_anchor(&self, ui: &Ui) {
        ui.data_mut(|data| data.remove::<Id>(ui.id().with(self.id).with("anchor")));
    }

    pub fn show<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
    ) -> Option<O> {
        let rows = rows.into_iter().map(|row| (row_id(row), row)).collect();
        self.show_rows(ui, rows, checked_rows, None, None, None)
    }

    /// Render an expandable heading and its matching rows for each group.
    pub fn show_grouped<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
        group: impl Fn(&T) -> ReflectedTableGroup,
    ) -> Option<O> {
        let rows = rows.into_iter().map(|row| (row_id(row), row)).collect();
        self.show_rows(ui, rows, checked_rows, Some(&group), None, None)
    }

    /// Reuse the row order while the source values and grouping remain stable.
    /// Callers clear the cached order when either input changes.
    pub fn show_cached<T: Facet<'static>>(
        &self,
        ui: &mut Ui,
        values: &[T],
        checked_rows: &mut HashMap<Id, bool>,
        order: &mut Option<ReflectedTableRows>,
        row_id: impl Fn(&T) -> Id,
        group: Option<&dyn Fn(&T) -> ReflectedTableGroup>,
    ) -> Option<O> {
        if self.columns.is_empty() {
            return None;
        }
        let sort = self.sort(ui);
        if order.as_ref().is_some_and(|order| order.sort != sort) {
            *order = None;
        }
        let prepared = order.get_or_insert_with(|| {
            let mut rows: Vec<_> = values
                .iter()
                .enumerate()
                .map(|(index, value)| (row_id(value), index))
                .collect();
            let shown = rows.len();
            let headings = self.prepare_rows(ui, &mut rows, sort, group, |index| &values[*index]);
            ReflectedTableRows {
                sort,
                indices: rows,
                headings,
                shown,
            }
        });
        let (navigation, group_toggled) = self.draw_rows(
            ui,
            prepared.indices.len(),
            &|index| {
                let (id, index) = prepared.indices[index];
                (id, Some(&values[index]))
            },
            &prepared.headings,
            checked_rows,
            None,
            None,
        );
        if group_toggled {
            *order = None;
        }
        navigation
    }

    /// Explore an already loaded set of rows using Facet-backed search, filters, and grouping.
    pub fn show_explorable<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
    ) -> Option<O> {
        self.show_explorable_rows(ui, rows, row_id, checked_rows, |_, _| false, None, None)
    }

    pub fn show_explorable_with_activation<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
        mut activate: impl FnMut(&'row T),
    ) -> Option<O> {
        self.show_explorable_rows(
            ui,
            rows,
            row_id,
            checked_rows,
            |_, _| false,
            Some(&mut activate),
            None,
        )
    }

    /// Keep expansion keyed by the same stable identities as selection across
    /// filtering, sorting and grouping.
    pub fn show_explorable_with_details<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
        mut activate: impl FnMut(&'row T),
        details: &mut dyn ReflectedTableRowDetails<'row, O>,
    ) -> Option<O> {
        self.show_explorable_rows(
            ui,
            rows,
            row_id,
            checked_rows,
            |_, _| false,
            Some(&mut activate),
            Some(details),
        )
    }

    pub fn show_explorable_matching<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
        extra_match: impl Fn(&T, &str) -> bool,
    ) -> Option<O> {
        self.show_explorable_rows(ui, rows, row_id, checked_rows, extra_match, None, None)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Independent matching, activation and detail callbacks"
    )]
    fn show_explorable_rows<'row, T: Facet<'static> + 'row>(
        &self,
        ui: &mut Ui,
        rows: impl IntoIterator<Item = &'row T>,
        row_id: impl Fn(&T) -> Id,
        checked_rows: &mut HashMap<Id, bool>,
        extra_match: impl Fn(&T, &str) -> bool,
        activate: Option<&mut dyn FnMut(&'row T)>,
        details: Option<&mut dyn ReflectedTableRowDetails<'row, O>>,
    ) -> Option<O> {
        let all_rows: Vec<&'row T> = rows.into_iter().collect();
        let total = all_rows.len();
        let (sample_kinds, custom_presentations) =
            self.sample_column_metadata(Some(T::SHAPE), total.min(16), |index| {
                all_rows.get(index).map(|row| (*row).into())
            });
        let (search, grouping, filters) =
            self.show_exploration_controls(ui, &sample_kinds, &custom_presentations);
        let rows: Vec<_> = all_rows
            .into_iter()
            .filter(|row| self.matches_search(*row, &search) || extra_match(*row, &search))
            .filter(|row| {
                filters
                    .iter()
                    .all(|filter| filter.matches_with((*row).into(), &self.semantics))
            })
            .map(|row| (row_id(row), row))
            .collect();
        if self.result_count {
            show_inventory_footer(ui, self.id, rows.len(), total, self.status);
        }
        let no_match = !self.result_count && !search.is_empty() && rows.is_empty();
        let navigation = if let Some(column) =
            grouping.and_then(|field| self.columns.iter().find(|column| column.field == field))
        {
            self.show_rows(
                ui,
                rows,
                checked_rows,
                Some(&|row| group_by_column(column, row, &self.semantics)),
                activate,
                details,
            )
        } else {
            self.show_rows(ui, rows, checked_rows, None, activate, details)
        };
        if no_match {
            ui.label("No rows match the search.");
        }
        navigation
    }

    fn sample_column_metadata<'row>(
        &self,
        root_shape: Option<&'static Shape>,
        sample_count: usize,
        value_at: impl Fn(usize) -> Option<ReflectedValue<'row>>,
    ) -> (
        Vec<ReflectedValueKind>,
        Vec<Vec<ReflectedValuePresentationDescriptor>>,
    ) {
        let mut kinds = vec![ReflectedValueKind::Other; self.columns.len()];
        let mut shapes: Vec<Option<&'static Shape>> = self
            .columns
            .iter()
            .map(|column| root_shape.and_then(|root| shape_at_field_path(root, column.field)))
            .collect();
        for row_idx in 0..sample_count {
            let Some(row) = value_at(row_idx) else {
                continue;
            };
            let mut unresolved = false;
            for (col_idx, column) in self.columns.iter().enumerate() {
                if kinds[col_idx] != ReflectedValueKind::Other && shapes[col_idx].is_some() {
                    continue;
                }
                if let Some(cell) = row.column(column.field) {
                    if kinds[col_idx] == ReflectedValueKind::Other {
                        let kind = cell.kind();
                        if kind != ReflectedValueKind::Other {
                            kinds[col_idx] = kind;
                        }
                    }
                    if shapes[col_idx].is_none()
                        && let Some(unwrapped) = cell.table_value()
                    {
                        shapes[col_idx] = Some(unwrapped.peek().shape());
                    }
                }
                if kinds[col_idx] == ReflectedValueKind::Other || shapes[col_idx].is_none() {
                    unresolved = true;
                }
            }
            if !unresolved {
                break;
            }
        }
        let custom_presentations = shapes
            .into_iter()
            .map(|shape| {
                shape.map_or_else(Vec::new, |shape| {
                    self.semantics.custom_presentations_for_shape(shape)
                })
            })
            .collect();
        (kinds, custom_presentations)
    }

    fn show_exploration_controls(
        &self,
        ui: &mut Ui,
        sample_kinds: &[ReflectedValueKind],
        custom_presentations: &[Vec<ReflectedValuePresentationDescriptor>],
    ) -> (String, Option<&'static str>, Vec<TableFilter>) {
        let table_id = ui.id().with(self.id);
        let search_id = table_id.with("search");
        let grouping_id = table_id.with("grouping");
        let mut search = self.search_text(ui);
        let previous_grouping = ui
            .data(|data| data.get_temp::<Option<&'static str>>(grouping_id))
            .unwrap_or(self.initial_grouping);
        let mut grouping = previous_grouping
            .filter(|field| self.columns.iter().any(|column| column.field == *field));
        let (search_changed, filters, filters_changed) = ui
            .horizontal_wrapped(|ui| {
                let changed = portal_search_with_id(
                    ui,
                    search_id.with("input"),
                    &mut search,
                    self.search_hint,
                    270.0,
                )
                .changed();
                if !self.columns.is_empty() {
                    let label = grouping
                        .and_then(|field| self.columns.iter().find(|column| column.field == field))
                        .map_or("None", |column| column.label.as_ref());
                    ui.push_id(grouping_id, |ui| {
                        portal_filter_chip(ui, format!("Group by · {label}"), |ui| {
                            if ui.selectable_value(&mut grouping, None, "None").clicked() {
                                ui.close();
                            }
                            for column in self
                                .columns
                                .iter()
                                .filter(|column| column.can_group)
                                .chain(self.columns.iter().filter(|column| !column.can_group))
                            {
                                if ui
                                    .selectable_value(
                                        &mut grouping,
                                        Some(column.field),
                                        column.label.as_ref(),
                                    )
                                    .clicked()
                                {
                                    ui.close();
                                }
                            }
                        });
                    });
                    let _ = ReflectedTableColumnsState::show_controls_with_custom(
                        ui,
                        self.id,
                        self.columns,
                        sample_kinds,
                        custom_presentations,
                    );
                }
                let (filters, filters_changed) =
                    TableFilter::controls(ui, table_id.with("filters"), self.columns);
                (changed, filters, filters_changed)
            })
            .inner;
        if search_changed || filters_changed || grouping != previous_grouping {
            self.reset_selection_anchor(ui);
            ui.data_mut(|data| {
                if search_changed {
                    data.insert_temp(search_id, search.clone());
                }
                data.insert_temp(grouping_id, grouping);
            });
        }
        (search.trim().to_lowercase(), grouping, filters)
    }

    /// Match a lowercase substring in a row's visible values and linked identifiers.
    #[must_use]
    pub fn matches_search(&self, row: &impl Facet<'static>, search: &str) -> bool {
        self.matches_reflected_search(row.into(), search)
    }

    fn matches_reflected_search(&self, row: ReflectedValue<'_>, search: &str) -> bool {
        if search.is_empty() {
            return true;
        }
        self.columns.iter().any(|column| {
            std::iter::once(column.field)
                .chain(column.secondary_text)
                .chain(column.link_field.filter(|field| *field != column.field))
                .chain(
                    column
                        .identifier_field
                        .filter(|field| *field != column.field),
                )
                .filter_map(|field| row.column(field))
                .any(|value| {
                    let matches = |text: String| text.to_lowercase().contains(search);
                    let shape_matches = self.inline_height.is_some()
                        && (self.semantics.shape_label(value).is_some_and(matches)
                            || self
                                .semantics
                                .shape_expanded_text(value)
                                .is_some_and(matches));
                    shape_matches || self.semantics.table_text(value).is_some_and(matches)
                })
        })
    }

    fn show_rows<'row, R: Copy + Into<ReflectedValue<'row>>>(
        &self,
        ui: &mut Ui,
        mut rows: Vec<(Id, R)>,
        checked_rows: &mut HashMap<Id, bool>,
        group: Option<&dyn Fn(R) -> ReflectedTableGroup>,
        activate: Option<&mut dyn FnMut(R)>,
        details: Option<&mut dyn ReflectedTableRowDetails<'row, O>>,
    ) -> Option<O> {
        if self.columns.is_empty() {
            return None;
        }
        let headings = self.prepare_rows(ui, &mut rows, self.sort(ui), group, |row| *row);
        // Prevent bulk edits to hidden rows after filtering or collapsing a group.
        if details.is_some() && !checked_rows.is_empty() {
            let visible = rows.iter().map(|(id, _)| *id).collect::<HashSet<_>>();
            checked_rows.retain(|id, _| visible.contains(id));
        }
        self.draw_rows(
            ui,
            rows.len(),
            &|index| {
                let (id, row) = rows[index];
                (id, Some(row))
            },
            &headings,
            checked_rows,
            activate,
            details,
        )
        .0
    }

    fn sort(&self, ui: &Ui) -> ReflectedTableSort {
        let sort_id = ui.id().with(self.id).with("sort");
        ui.data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
            .filter(|sort| sort.column < self.columns.len())
            .unwrap_or(self.initial_sort)
    }

    fn prepare_rows<'row, R: Copy + Into<ReflectedValue<'row>>, K>(
        &self,
        ui: &Ui,
        rows: &mut Vec<(Id, K)>,
        sort: ReflectedTableSort,
        group: Option<&dyn Fn(R) -> ReflectedTableGroup>,
        value: impl Fn(&K) -> R,
    ) -> Vec<ReflectedTableGroupHeading> {
        let table_id = ui.id().with(self.id);
        let field = self.columns[sort.column].field;
        let headings = group.map_or_else(Vec::new, |group| {
            group_rows(ui, table_id, rows, field, sort, &|row| group(value(row)))
        });
        if headings.is_empty() {
            sort_rows(
                rows,
                field,
                sort,
                self.inline_height.is_some(),
                &self.semantics,
                value,
            );
        } else {
            for heading in &headings {
                sort_rows(
                    &mut rows[heading.visible_rows.clone()],
                    field,
                    sort,
                    self.inline_height.is_some(),
                    &self.semantics,
                    &value,
                );
            }
        }
        headings
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "Draw shared inventory rows with distinct selection, activation, column presentation, and expansion behaviors"
    )]
    fn draw_rows<'row, R: Copy + Into<ReflectedValue<'row>>>(
        &self,
        ui: &mut Ui,
        row_count: usize,
        row_at: &dyn Fn(usize) -> (Id, Option<R>),
        headings: &[ReflectedTableGroupHeading],
        checked_rows: &mut HashMap<Id, bool>,
        mut activate: Option<&mut dyn FnMut(R)>,
        details: Option<&mut dyn ReflectedTableRowDetails<'row, O>>,
    ) -> (Option<O>, bool) {
        let mut built_in_inspector = ReflectedTableObjectDetails;
        let mut details: Option<&mut dyn ReflectedTableRowDetails<'row, O>> =
            details.or_else(|| {
                self.object_inspector.then_some(
                    &mut built_in_inspector as &mut dyn ReflectedTableRowDetails<'row, O>,
                )
            });
        let table_id = ui.id().with(self.id);
        let sort_id = table_id.with("sort");
        let anchor_id = table_id.with("anchor");
        let mut sort = self.sort(ui);
        let column_prefs =
            ReflectedTableColumnsState::load(ui.ctx(), self.id).reconcile(self.columns);
        let visible_columns =
            ReflectedTableColumnsState::visible_entries(&column_prefs, self.columns);
        let now = Timestamp::now();
        let expandable = details.is_some();
        let expansion_id = self.row_expansion_id(ui);
        let mut expanded = expandable
            .then(|| ui.data(|data| data.get_temp::<HashSet<Id>>(expansion_id)))
            .flatten()
            .unwrap_or_default();
        let mut detail_positions = Vec::new();
        if let Some(details) = details.as_deref()
            && !expanded.is_empty()
        {
            for index in 0..row_count {
                let (id, value) = row_at(index);
                if expanded.contains(&id)
                    && let Some(value) = value
                {
                    let reflected = value.into();
                    let detail_height = if let Some(inspectable) =
                        details.inspectable_value(reflected)
                    {
                        let has_summary = details.has_custom_summary();
                        let format =
                            ReflectedObjectInspector::load_format(ui.ctx(), self.id, has_summary);
                        if has_summary && format == ReflectedObjectFormat::Summary {
                            details.height(reflected) + DETAIL_FORMAT_BAR_HEIGHT
                        } else {
                            let inspector_id = expansion_id.with(id).with("object-inspector");
                            ReflectedObjectInspector::estimated_height(
                                ui.ctx(),
                                inspector_id,
                                inspectable,
                                format,
                            ) + DETAIL_FORMAT_BAR_HEIGHT
                        }
                    } else {
                        details.height(reflected)
                    };
                    let headings_before =
                        headings.partition_point(|heading| heading.visible_rows.start <= index);
                    detail_positions.push((
                        index + headings_before + detail_positions.len() + 1,
                        index,
                        detail_height,
                    ));
                }
            }
        }
        let min_width = if self.selection_enabled { 40.0 } else { 0.0 }
            + if expandable { 32.0 } else { 0.0 }
            + visible_columns
                .iter()
                .map(|(source_index, _)| self.columns[*source_index].initial_width())
                .sum::<f32>();
        let height = self.inline_height.unwrap_or_else(|| ui.available_height());
        let body_height = (height - 16.0).max(0.0);
        let row_height = if visible_columns
            .iter()
            .any(|(source_index, _)| self.columns[*source_index].secondary_text.is_some())
        {
            40.0
        } else {
            29.0
        };
        let modifiers = ui.input(|input| input.modifiers);
        let mut navigation = None;
        let mut selection = None;
        let mut hovered_row = None;
        let mut group_toggled = false;
        let mut expansion_changed = false;
        ScrollArea::horizontal().id_salt(self.id).show(ui, |ui| {
            ui.set_min_width(min_width);
            show_inventory_table(ui, |table| {
                let mut table = table.id_salt(self.id).max_scroll_height(body_height);
                if self.inline_height.is_some() {
                    // The enclosing scroll area reports only its viewport height,
                    // even for sections farther down its content. Give the inner
                    // table its own viewport before egui clips it.
                    table = table.min_scrolled_height(body_height);
                }
                if self.selection_enabled {
                    table = table.column(Column::exact(32.0).resizable(false));
                }
                if expandable {
                    table = table.column(Column::exact(28.0).resizable(false));
                }
                for (source_index, _) in &visible_columns {
                    table = table.column(self.columns[*source_index].layout());
                }
                table
                    .header(28.0, |mut header| {
                        if self.selection_enabled {
                            header.col(|ui| {
                                let selected = if checked_rows.is_empty() {
                                    0
                                } else {
                                    (0..row_count)
                                        .filter(|&index| {
                                            checked_rows.get(&row_at(index).0) == Some(&true)
                                        })
                                        .count()
                                };
                                let mut all = row_count != 0 && selected == row_count;
                                let indeterminate = selected > 0 && !all;
                                if ui
                                    .add(
                                        Checkbox::without_text(&mut all)
                                            .indeterminate(indeterminate),
                                    )
                                    .tooltip_above("Select visible rows")
                                    .changed()
                                {
                                    for index in 0..row_count {
                                        checked_rows.insert(row_at(index).0, all);
                                    }
                                    ui.data_mut(|data| data.remove::<Id>(anchor_id));
                                }
                            });
                        }
                        if expandable {
                            header.col(|_| {});
                        }
                        for (source_index, _) in &visible_columns {
                            let column = &self.columns[*source_index];
                            header.col(|ui| {
                                sort.show_column_header_with_hint(
                                    ui,
                                    &column.label,
                                    *source_index,
                                    sort_id,
                                    column.header_hint,
                                );
                            });
                        }
                    })
                    .body(|mut body| {
                        let background = TableRowBackground::new(&mut body);
                        if self.inline_height.is_some() {
                            // An outer scroll area can clip every row. Reserve the
                            // full body even when the virtual row iterator draws none.
                            let spacing = body.ui_mut().spacing().item_spacing.y;
                            let regular_height =
                                (row_count + headings.len()) as f32 * (row_height + spacing);
                            let details_height = detail_positions
                                .iter()
                                .map(|entry| entry.2 + spacing)
                                .sum::<f32>();
                            body.ui_mut()
                                .set_min_height(regular_height + details_height);
                            if !body.ui_mut().clip_rect().is_positive() {
                                return;
                            }
                        }
                        let draw = |mut row: TableRow<'_, '_>| {
                            let row_index = row.index();
                            let details_before =
                                detail_positions.partition_point(|entry| entry.0 < row_index);
                            if let Some(&(position, index, height)) =
                                detail_positions.get(details_before)
                                && position == row_index
                                && let Some(details) = details.as_deref_mut()
                                && let (id, Some(value)) = row_at(index)
                            {
                                row.col(|ui| {
                                    let detail_id = expansion_id.with(id);
                                    let mut child = background.spanning_ui(
                                        ui,
                                        detail_id,
                                        Layout::top_down(Align::Min),
                                        Vec2::new(8.0, 4.0),
                                    );
                                    let reflected = value.into();
                                    if let Some(inspectable) = details.inspectable_value(reflected)
                                    {
                                        let has_summary = details.has_custom_summary();
                                        let format = ReflectedObjectInspector::show_format_bar(
                                            &mut child,
                                            self.id,
                                            has_summary,
                                            inspectable,
                                        );
                                        let inner_height =
                                            (height - DETAIL_FORMAT_BAR_HEIGHT).max(48.0);
                                        if has_summary && format == ReflectedObjectFormat::Summary {
                                            if let Some(open) =
                                                details.show(&mut child, reflected, inner_height)
                                            {
                                                navigation = Some(open);
                                            }
                                        } else {
                                            ReflectedObjectInspector::show_body(
                                                &mut child,
                                                detail_id.with("object-inspector"),
                                                inspectable,
                                                format,
                                                inner_height,
                                            );
                                        }
                                    } else if let Some(open) =
                                        details.show(&mut child, reflected, height)
                                    {
                                        navigation = Some(open);
                                    }
                                });
                                return;
                            }
                            let display_index = row_index - details_before;
                            let headings_before = headings
                                .partition_point(|heading| heading.display_index < display_index);
                            if let Some(heading) = headings.get(headings_before)
                                && heading.display_index == display_index
                            {
                                group_toggled |= heading.show(
                                    &mut row,
                                    &background,
                                    table_id,
                                    self.selection_enabled,
                                    |ui| {
                                        let count = heading
                                            .visible_rows
                                            .clone()
                                            .filter(|&i| {
                                                checked_rows.get(&row_at(i).0) == Some(&true)
                                            })
                                            .count();
                                        let mut all = heading.expanded && count == heading.count;
                                        let partial = count > 0 && !all;
                                        if ui
                                            .add_enabled(
                                                heading.expanded,
                                                Checkbox::without_text(&mut all)
                                                    .indeterminate(partial),
                                            )
                                            .tooltip_above("Check all rows in this group")
                                            .changed()
                                        {
                                            for index in heading.visible_rows.clone() {
                                                checked_rows.insert(row_at(index).0, all);
                                            }
                                            ui.data_mut(|data| data.remove::<Id>(anchor_id));
                                        }
                                        all
                                    },
                                );
                                return;
                            }
                            let index = display_index - headings_before;
                            let (id, Some(value)) = row_at(index) else {
                                return;
                            };
                            let reflected = value.into();
                            let mut checked = checked_rows.get(&id) == Some(&true);
                            let mut row_hovered = false;
                            if self.selection_enabled {
                                row_hovered |= background.first_cell(&mut row, |ui| {
                                    if ui
                                        .add(Checkbox::without_text(&mut checked))
                                        .tooltip_above("Select row")
                                        .changed()
                                    {
                                        selection = Some((index, checked));
                                    }
                                    checked
                                });
                            }
                            if expandable {
                                let mut toggle = |ui: &mut Ui| {
                                    let open = expanded.contains(&id);
                                    if ui
                                        .add(
                                            Button::new(if open { "▾" } else { "▸" })
                                                .frame(false)
                                                .min_size(Vec2::new(22.0, 22.0)),
                                        )
                                        .tooltip_above(if open {
                                            "Collapse result"
                                        } else {
                                            "Expand result"
                                        })
                                        .clicked()
                                    {
                                        if open {
                                            expanded.remove(&id);
                                        } else {
                                            expanded.insert(id);
                                        }
                                        expansion_changed = true;
                                        ui.ctx().request_repaint();
                                    }
                                };
                                if self.selection_enabled {
                                    row.col(toggle);
                                } else {
                                    row_hovered |= background.first_cell(&mut row, |ui| {
                                        toggle(ui);
                                        checked
                                    });
                                }
                            }
                            for (visible_index, (source_index, pref)) in
                                visible_columns.iter().enumerate()
                            {
                                let column = &self.columns[*source_index];
                                let presentation = &pref.presentation;
                                let resolved_presentation =
                                    presentation.resolve(&column.default_presentation);
                                let mut show_cell = |ui: &mut Ui| {
                                    let cell = reflected.column(column.field);
                                    if let (Some(render), Some(cell)) = (column.render_cell, cell)
                                        && *resolved_presentation
                                            == ReflectedValuePresentation::Default
                                    {
                                        render(ui, cell);
                                        return;
                                    }
                                    if self.inline_height.is_some()
                                        && *resolved_presentation
                                            == ReflectedValuePresentation::Default
                                        && let Some(cell) = cell
                                        && let Some(shape_open) = self.semantics.show_shape_cell(
                                            ui,
                                            table_id.with((id, *source_index)),
                                            reflected,
                                            cell,
                                        )
                                    {
                                        if let Some(open) = shape_open {
                                            navigation = Some(open);
                                        }
                                        return;
                                    }
                                    if let Some(icon) = column.icon(ui, reflected) {
                                        let size = if column.secondary_text.is_some() {
                                            24.0
                                        } else {
                                            16.0
                                        };
                                        match icon {
                                            ShellIcon::Image(source) => {
                                                let radius =
                                                    if matches!(source, ImageSource::Texture(_)) {
                                                        CornerRadius::same(12)
                                                    } else {
                                                        CornerRadius::ZERO
                                                    };
                                                ui.add(
                                                    Image::new(source)
                                                        .fit_to_exact_size(Vec2::splat(size))
                                                        .corner_radius(radius),
                                                );
                                            }
                                            other => {
                                                let tint = ui.visuals().text_color();
                                                other.add_inline(ui, Vec2::splat(size), tint);
                                            }
                                        }
                                    }
                                    let (text, inspect) = if let Some(text) =
                                        cell.and_then(|value| {
                                            self.semantics.table_text_with_presentation(
                                                value,
                                                presentation,
                                                &column.default_presentation,
                                                now,
                                            )
                                        }) {
                                        (text, None)
                                    } else if self.inline_height.is_some()
                                        && let Some(cell) = cell
                                        && let Some(summary) = cell.table_compound_summary()
                                    {
                                        (summary, Some(cell))
                                    } else {
                                        ("—".to_owned(), None)
                                    };
                                    let mut show_value = |ui: &mut Ui| {
                                        let open =
                                            column.navigation_open_with(reflected, &self.semantics);
                                        if open.is_some()
                                            || (column.activates_row && activate.is_some())
                                        {
                                            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                                            let response = ui.link(&text);
                                            // Local row actions reserve Ctrl/Command-click for
                                            // selection. A typed link otherwise opens in the background.
                                            let select =
                                                self.selection_enabled && response.clicked();
                                            if select && modifiers.shift {
                                                selection = Some((index, true));
                                            } else if select
                                                && column.activates_row
                                                && (modifiers.command || modifiers.ctrl)
                                            {
                                                selection = Some((index, !checked));
                                            } else if let Some(link) = open {
                                                if let Some(open) =
                                                    O::from_link_response(&response, || {
                                                        Some(match self.scope_link {
                                                            Some(scope) => scope(link),
                                                            None => link,
                                                        })
                                                    })
                                                {
                                                    navigation = Some(open);
                                                }
                                            } else if response.clicked()
                                                && let Some(activate) = activate.as_deref_mut()
                                            {
                                                activate(value);
                                            }
                                            response
                                        } else {
                                            let label = Label::new(&text).truncate();
                                            ui.add(if inspect.is_some() {
                                                label.sense(Sense::click())
                                            } else {
                                                label
                                            })
                                        }
                                    };
                                    let secondary_text = column
                                        .secondary_text
                                        .and_then(|field| reflected.column(field))
                                        .and_then(|value| self.semantics.table_text(value))
                                        .filter(|secondary| secondary != &text);
                                    let response = if let Some(secondary_text) = secondary_text {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            let response = show_value(ui);
                                            ui.add(
                                                Label::new(
                                                    RichText::new(&secondary_text).weak().small(),
                                                )
                                                .truncate(),
                                            )
                                            .tooltip_above(secondary_text);
                                            response
                                        })
                                        .inner
                                    } else {
                                        show_value(ui)
                                    };
                                    if let Some(identity) = column
                                        .identifier_field
                                        .or(column.link_field)
                                        .and_then(|field| reflected.column(field))
                                        .and_then(|value| self.semantics.table_text(value))
                                    {
                                        response.tooltip_above(&identity).context_menu(|ui| {
                                            if ui.button("Copy identifier").clicked() {
                                                ui.ctx().copy_text(identity);
                                                ui.close();
                                            }
                                            if ui.button("Copy value").clicked() {
                                                ui.ctx().copy_text(text);
                                                ui.close();
                                            }
                                        });
                                    } else if let Some(cell) = inspect {
                                        response
                                            .tooltip_above("Right-click to inspect")
                                            .context_menu(|ui| {
                                                ScrollArea::both()
                                                    .max_width(360.0)
                                                    .max_height(260.0)
                                                    .show(ui, |ui| {
                                                        self.semantics
                                                            .show_compound_inspector(ui, cell);
                                                    });
                                            });
                                    } else {
                                        response.tooltip_above(text);
                                    }
                                };
                                if visible_index == 0 && !self.selection_enabled && !expandable {
                                    row_hovered |= background.first_cell(&mut row, |ui| {
                                        show_cell(ui);
                                        checked
                                    });
                                } else {
                                    row.col(show_cell);
                                }
                            }
                            if row_hovered {
                                hovered_row = Some(id);
                            }
                        };
                        // egui draws only the viewport and a small boundary buffer.
                        if detail_positions.is_empty() {
                            body.rows(row_height, row_count + headings.len(), draw);
                        } else {
                            let mut positions = detail_positions.iter().peekable();
                            let heights = (0..row_count + headings.len() + detail_positions.len())
                                .map(|index| {
                                    positions
                                        .next_if(|entry| entry.0 == index)
                                        .map_or(row_height, |entry| entry.2)
                                });
                            body.heterogeneous_rows(heights, draw);
                        }
                    });
            });
        });

        let hovered_storage_id = self.hovered_row_storage_id(ui);
        ui.data_mut(|data| {
            if let Some(id) = hovered_row {
                data.insert_temp(hovered_storage_id, id);
            } else {
                data.remove::<Id>(hovered_storage_id);
            }
        });
        if expansion_changed {
            ui.data_mut(|data| data.insert_temp(expansion_id, expanded));
        }
        if let Some((index, checked)) = selection {
            let anchor = modifiers
                .shift
                .then(|| ui.data(|data| data.get_temp::<Id>(anchor_id)))
                .flatten()
                .and_then(|id| (0..row_count).find(|&index| row_at(index).0 == id));
            let start = anchor.unwrap_or(index);
            for index in start.min(index)..=start.max(index) {
                checked_rows.insert(row_at(index).0, checked);
            }
            if anchor.is_none() {
                ui.data_mut(|data| data.insert_temp(anchor_id, row_at(index).0));
            }
            ui.ctx().request_repaint();
        }
        (navigation, group_toggled)
    }
}

fn unwrap_shape(mut shape: &'static Shape) -> &'static Shape {
    for _ in 0..8 {
        match shape.def {
            Def::Option(option) => shape = option.t,
            Def::Pointer(pointer) => {
                if let Some(pointee) = pointer.pointee {
                    shape = pointee;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    shape
}

fn shape_at_field_path(root: &'static Shape, path: &str) -> Option<&'static Shape> {
    let mut current = unwrap_shape(root);
    if path.is_empty() {
        return Some(current);
    }
    let mut remaining = path;
    while !remaining.is_empty() {
        current = unwrap_shape(current);
        let Type::User(UserType::Struct(record)) = current.ty else {
            return None;
        };
        if let Some(field) = record
            .fields
            .iter()
            .find(|field| field.name == remaining && !field.is_sensitive())
        {
            return Some(unwrap_shape(field.shape()));
        }
        let (segment, rest) = remaining.split_once('.')?;
        if rest.is_empty() {
            return None;
        }
        let field = record
            .fields
            .iter()
            .find(|field| field.name == segment && !field.is_sensitive())?;
        current = field.shape();
        remaining = rest;
    }
    Some(unwrap_shape(current))
}

fn group_by_column<'row, O, S>(
    column: &ReflectedTableColumn<O>,
    row: impl Into<ReflectedValue<'row>>,
    semantics: &S,
) -> ReflectedTableGroup
where
    O: ReflectedTableLink,
    S: ReflectedTableSemantics<O>,
{
    let row = row.into();
    let label = row
        .column(column.field)
        .and_then(|value| semantics.table_text(value));
    let identity = column
        .identifier_field
        .into_iter()
        .chain(column.link_field)
        .find_map(|field| {
            row.column(field)
                .and_then(|value| semantics.table_text(value))
        });
    ReflectedTableGroup {
        id: Id::new((column.field, identity.as_deref().or(label.as_deref()))),
        field: Some(column.field),
        label: label
            .or(identity)
            .unwrap_or_else(|| "Unspecified".to_owned()),
    }
}

fn group_rows<T>(
    ui: &Ui,
    table_id: Id,
    rows: &mut Vec<(Id, T)>,
    sort_field: &str,
    sort: ReflectedTableSort,
    group_for: &dyn Fn(&T) -> ReflectedTableGroup,
) -> Vec<ReflectedTableGroupHeading> {
    let mut groups = HashMap::new();
    for (id, value) in rows.drain(..) {
        let group = group_for(&value);
        let (_, items) = groups
            .entry(group.id)
            .or_insert_with(|| (group, Vec::new()));
        items.push((id, value));
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    let group_sort = if groups
        .first()
        .is_some_and(|(group, _)| group.field == Some(sort_field))
    {
        sort
    } else {
        ReflectedTableSort::INITIAL
    };
    groups.sort_by_cached_key(|(group, _)| (group_sort.text_key(&group.label), group.id.value()));
    if group_sort.descending {
        groups.reverse();
    }
    let mut headings = Vec::with_capacity(groups.len());
    for (group, items) in groups {
        let start = rows.len();
        let count = items.len();
        let id = ReflectedTableGroupHeading::expansion_id(table_id, group.id);
        let expanded = ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(true);
        if expanded {
            rows.extend(items);
        }
        headings.push(ReflectedTableGroupHeading {
            group,
            display_index: start + headings.len(),
            visible_rows: start..rows.len(),
            count,
            expanded,
        });
    }
    headings
}

fn sort_rows<'row, O, S, R, K>(
    rows: &mut [(Id, K)],
    field: &str,
    sort: ReflectedTableSort,
    use_shape_renderers: bool,
    semantics: &S,
    value: impl Fn(&K) -> R,
) where
    O: ReflectedTableLink,
    S: ReflectedTableSemantics<O>,
    R: Into<ReflectedValue<'row>>,
{
    rows.sort_by_cached_key(|(id, row)| {
        let reflected = value(row).into();
        let key = reflected.column(field).map(|cell| {
            let label = use_shape_renderers
                .then(|| semantics.shape_label(cell))
                .flatten();
            if let Some(label) = label {
                (None, sort.text_key(&label))
            } else if sort.from_right {
                (
                    None,
                    semantics
                        .table_text(cell)
                        .map_or_else(String::new, |text| sort.text_key(&text)),
                )
            } else {
                semantics.table_sort_key(cell)
            }
        });
        (key, reflected.arrival_ordinal(), id.value())
    });
    if sort.descending {
        rows.reverse();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_reflected_table_semantics::DefaultReflectedTableSemantics;
    use crate::portal_route::PortalRoute;
    use crate::shell_tab_open::ShellTabOpen;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::FullOutput;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use facet_reflect::Peek;

    #[derive(Facet)]
    struct Record {
        label: String,
        id: String,
        #[facet(sensitive)]
        credential: String,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum TestRoute {
        Home,
        Detail(String),
    }

    impl PortalRoute for TestRoute {
        fn home() -> Self {
            Self::Home
        }
    }

    #[test]
    fn stream_arrival_sorts_numerically_and_breaks_batch_ties_in_delivery_order() {
        use crate::stream_arrival::StreamArrival;
        let arrivals = [10, 2, 1].map(|ordinal| StreamArrival {
            ordinal,
            received_at: jiff::Timestamp::UNIX_EPOCH,
        });
        let names = ["A", "B", "Z"].map(str::to_owned);
        for field in [StreamArrival::ORDINAL, StreamArrival::RECEIVED] {
            let mut rows = [(Id::new(0), 0usize), (Id::new(1), 1), (Id::new(2), 2)];
            sort_rows::<(), DefaultReflectedTableSemantics, _, _>(
                &mut rows,
                field,
                ReflectedTableSort::INITIAL,
                true,
                &DefaultReflectedTableSemantics,
                |index| ReflectedValue::new(&names[*index]).with_arrival(Some(&arrivals[*index])),
            );
            assert_eq!(rows.map(|(_, index)| index), [2, 1, 0]);
        }
    }

    #[test]
    fn inline_rows_render_after_scrolling_to_a_cell_below_the_initial_viewport() {
        let rows = vec!["Visible result row".to_owned(), "Another row".to_owned()];
        let columns = [ReflectedTableColumn::<()>::new("Result", "")];
        let mut output = Context::default().run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(620.0, 230.0))),
                ..Default::default()
            },
            |ui| {
                ScrollArea::vertical()
                    .max_height(185.0)
                    .vertical_scroll_offset(190.0)
                    .show(ui, |ui| {
                        ui.add_space(210.0);
                        ReflectedTable::new("inline-result", &columns)
                            .without_selection()
                            .show_inline(ui, 240.0, Peek::new(&rows).into_list_like().unwrap());
                    });
            },
        );
        output.textures_delta.clear();
        assert!(output.shapes.iter().any(|clipped| match &clipped.shape {
            Shape::Text(text) => {
                text.galley.text() == "Visible result row"
                    && clipped
                        .clip_rect
                        .contains(text.visual_bounding_rect().center())
            }
            _ => false,
        }));
    }

    struct Details;

    impl<'row> ReflectedTableRowDetails<'row, ()> for Details {
        fn height(&self, _row: ReflectedValue<'row>) -> f32 {
            36.0
        }

        fn show(&mut self, ui: &mut Ui, row: ReflectedValue<'row>, _height: f32) -> Option<()> {
            ui.label(row.table_text()?);
            None
        }
    }

    #[test]
    fn group_heading_spans_columns_and_toggles_from_the_count() {
        let rows = [Record {
            label: "Example command family".into(),
            id: "example-command".into(),
            credential: String::new(),
        }];
        let columns = [
            ReflectedTableColumn::<()>::new("Family", "label")
                .with_width(76.)
                .groupable(),
            ReflectedTableColumn::new("Command", "id").with_width(340.),
        ];
        for selection in [false, true] {
            let context = Context::default();
            let draw = |events| {
                let mut frame = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 400.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let mut table =
                            ReflectedTable::new("commands", &columns).initially_grouped_by("label");
                        if !selection {
                            table = table.without_selection();
                        }
                        table.show_explorable_with_details(
                            ui,
                            &rows,
                            |row| Id::new(&row.id),
                            &mut HashMap::new(),
                            |_| {},
                            &mut Details,
                        );
                    },
                );
                frame.textures_delta.clear();
                frame
            };
            let heading = |frame: &FullOutput, arrow| {
                let label = format!("{arrow} Example command family (1)");
                frame
                    .shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        Shape::Text(text) if text.galley.text() == label => {
                            assert!(!text.galley.elided);
                            let rect = text.visual_bounding_rect();
                            assert!(clipped.clip_rect.contains_rect(rect));
                            Some(rect.right_center() - Vec2::new(5.0, 0.0))
                        }
                        _ => None,
                    })
                    .expect("visible group name and count")
            };
            draw(vec![]);
            for (arrow, next, visible) in [("▾", "▸", false), ("▸", "▾", true)] {
                let pos = heading(&draw(vec![]), arrow);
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
                let frame = draw(vec![]);
                heading(&frame, next);
                assert_eq!(
                    frame.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(t) if t.galley.text() == "example-command")),
                    visible
                );
            }
        }
    }

    #[test]
    fn row_expansion_controls_update_only_the_matching_rows() {
        let context = Context::default();
        let rows = ["Zulu", "Alpha two", "Alpha one"];
        let columns = [ReflectedTableColumn::<()>::new("Name", "")];
        let draw = |search: &str, events| {
            let mut expansion_id = None;
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 540.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let table = ReflectedTable::new("matching-results", &columns)
                        .without_selection()
                        .with_row_expansion_controls();
                    expansion_id = Some(table.row_expansion_id(ui));
                    let search_id = ui.id().with(table.id).with("search");
                    ui.data_mut(|data| data.insert_temp(search_id, search.to_owned()));
                    table.show_inline_rows(
                        ui,
                        320.0,
                        rows.len(),
                        |index| rows.get(index).map(ReflectedValue::new),
                        Some(&mut Details),
                    );
                },
            );
            frame.textures_delta.clear();
            (frame, expansion_id.unwrap())
        };
        let click = |search, glyph| {
            let (frame, expansion_id) = draw(search, vec![]);
            let pos = frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(text) if text.galley.text() == glyph => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            for pressed in [true, false] {
                draw(
                    search,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
            context.data(|data| data.get_temp::<HashSet<Id>>(expansion_id).unwrap())
        };
        assert_eq!(
            click("Alpha", "+"),
            HashSet::from([Id::new(1usize), Id::new(2usize)])
        );
        assert_eq!(
            click("Zulu", "+"),
            HashSet::from([Id::new(0usize), Id::new(1usize), Id::new(2usize)])
        );
        assert_eq!(click("Alpha", "-"), HashSet::from([Id::new(0usize)]));
    }

    #[test]
    fn search_includes_linked_identifiers_and_respects_facet_sensitivity() {
        let columns = [
            ReflectedTableColumn::<()>::new("Name", "label").with_link("id"),
            ReflectedTableColumn::new("Credential", "credential"),
        ];
        let table = ReflectedTable::new("search", &columns);
        let row = Record {
            label: "Sample Resource".into(),
            id: "Synthetic-42".into(),
            credential: "Private Value".into(),
        };
        assert!(table.matches_search(&row, "sample resource"));
        assert!(table.matches_search(&row, "synthetic-42"));
        assert!(!table.matches_search(&row, "private value"));
    }

    #[test]
    fn progress_and_zero_results_keep_search_focus_and_header_position() {
        let context = Context::default();
        let columns = [ReflectedTableColumn::<()>::new("Name", "label")];
        let rows = [Record {
            label: "Initial entry".into(),
            id: "initial".into(),
            credential: String::new(),
        }];
        let mut search = String::new();
        let mut draw = |status, events| {
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let table = ReflectedTable::new("directory", &columns).with_status(status);
                    table.show_explorable(ui, &rows, |row| Id::new(&row.id), &mut HashMap::new());
                    search = table.search_text(ui);
                },
            );
            frame.textures_delta.clear();
            frame
        };
        let frame = draw(None, vec![]);
        let header_y = |frame: &FullOutput| {
            frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(shape) if shape.galley.text() == "Name ↑" => Some(shape.pos.y),
                    _ => None,
                })
                .unwrap()
        };
        let initial_header_y = header_y(&frame);
        let input = frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.text() == "Search results" => {
                    Some(shape.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        for pressed in [true, false] {
            draw(
                None,
                vec![
                    Event::PointerMoved(input),
                    Event::PointerButton {
                        pos: input,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        let focused = context.memory(|memory| memory.focused()).unwrap();
        for (status, letter) in [
            (Some("Loading directory entries"), "z"),
            (Some("Searching remote index"), "a"),
            (None, "b"),
        ] {
            let frame = draw(status, vec![Event::Text(letter.to_owned())]);
            assert!(context.memory(|memory| memory.has_focus(focused)));
            assert_eq!(header_y(&frame), initial_header_y);
        }
        assert_eq!(search, "zab");
    }

    #[test]
    fn right_click_sorts_cached_rows_by_the_end_of_the_column_value() {
        let context = Context::default();
        let columns = [ReflectedTableColumn::<()>::new("Name", "label")];
        let table = ReflectedTable::new("suffix-sort", &columns).without_selection();
        let rows = ["Alpha-z", "Zulu-a"].map(|label| Record {
            label: label.into(),
            id: label.into(),
            credential: String::new(),
        });
        let mut order = None;
        let mut draw = |events| {
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    table.show_cached(
                        ui,
                        &rows,
                        &mut HashMap::new(),
                        &mut order,
                        |row| Id::new(&row.id),
                        None,
                    );
                },
            );
            frame.textures_delta.clear();
            frame
        };
        let text_center = |frame: &FullOutput, label| {
            frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(shape) if shape.galley.text() == label => {
                        Some(shape.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let frame = draw(vec![]);
        // Secondary and primary click both reach the empty part of the header cell.
        let header = text_center(&frame, "Name ↑") + Vec2::new(100.0, 0.0);
        assert!(text_center(&frame, "Alpha-z").y < text_center(&frame, "Zulu-a").y);

        for (button, title, first, second) in [
            (PointerButton::Secondary, "Name ←↑", "Zulu-a", "Alpha-z"),
            (PointerButton::Secondary, "Name ←↓", "Alpha-z", "Zulu-a"),
            (PointerButton::Primary, "Name ↑", "Alpha-z", "Zulu-a"),
            (PointerButton::Primary, "Name ↓", "Zulu-a", "Alpha-z"),
        ] {
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(header),
                    Event::PointerButton {
                        pos: header,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            let frame = draw(vec![]);
            text_center(&frame, title);
            assert!(text_center(&frame, first).y < text_center(&frame, second).y);
        }
    }

    #[test]
    fn activating_a_filtered_sorted_row_uses_its_identity() {
        let context = Context::default();
        let columns = [ReflectedTableColumn::<()>::new("Name", "label").with_row_link()];
        let table = ReflectedTable::new("local-links", &columns)
            .without_selection()
            .with_result_count();
        let rows = ["Zulu project", "Outside search", "Alpha project"].map(|label| Record {
            label: label.into(),
            id: format!("id for {label}"),
            credential: String::new(),
        });
        let draw = |events, activated: &mut Option<String>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0))),
                events,
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                let search_id = ui.id().with(table.id).with("search");
                ui.data_mut(|data| data.insert_temp(search_id, "project".to_owned()));
                table.show_explorable_with_activation(
                    ui,
                    &rows,
                    |row| Id::new(&row.id),
                    &mut HashMap::new(),
                    |row| *activated = Some(row.id.clone()),
                );
            });
            output.textures_delta.clear();
            output
        };
        let mut activated = None;
        let frame = draw(vec![], &mut activated);
        let labels: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(shape) => Some((shape.galley.text(), shape.visual_bounding_rect())),
                _ => None,
            })
            .collect();
        assert!(labels.iter().all(|(label, _)| *label != "Outside search"));
        assert!(
            labels
                .iter()
                .any(|(label, _)| *label == "Showing 2 of 3 entries")
        );
        let row_pos = |name| {
            labels
                .iter()
                .find(|(label, _)| *label == name)
                .unwrap()
                .1
                .center()
        };
        let pos = row_pos("Alpha project");
        assert!(pos.y < row_pos("Zulu project").y);

        for pressed in [true, false] {
            draw(
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
                &mut activated,
            );
        }
        assert_eq!(activated.as_deref(), Some("id for Alpha project"));
    }

    #[test]
    fn shell_tab_open_navigation_handles_primary_and_background_clicks() {
        let row = Record {
            label: "Session Alpha".into(),
            id: "alpha-1".into(),
            credential: String::new(),
        };
        let columns = [
            ReflectedTableColumn::new("Name", "label").with_navigation(|row| {
                let record = row.get::<Record>()?;
                Some(ShellTabOpen::Current(TestRoute::Detail(record.id.clone())))
            }),
        ];
        let context = Context::default();
        let table = ReflectedTable::new("shell-links", &columns);
        let mut checked = HashMap::new();
        let mut draw = |events| {
            let mut destination = None;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    destination = table.show(ui, [&row], |row| Id::new(&row.id), &mut checked);
                },
            );
            output.textures_delta.clear();
            (output, destination)
        };
        let (frame, _) = draw(vec![]);
        let pos = frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.text() == row.label => {
                    Some(shape.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        for (button, modifiers, expected) in [
            (
                PointerButton::Primary,
                Modifiers::NONE,
                ShellTabOpen::Current(TestRoute::Detail("alpha-1".into())),
            ),
            (
                PointerButton::Middle,
                Modifiers::NONE,
                ShellTabOpen::Background(TestRoute::Detail("alpha-1".into())),
            ),
            (
                PointerButton::Primary,
                Modifiers::CTRL,
                ShellTabOpen::Background(TestRoute::Detail("alpha-1".into())),
            ),
        ] {
            let click = |pressed| {
                vec![
                    Event::ModifiersChanged(modifiers),
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    },
                ]
            };
            draw(click(true));
            let (_, destination) = draw(click(false));
            assert_eq!(destination, Some(expected));
        }
        assert!(checked.is_empty());
    }

    #[test]
    fn grouping_keeps_distinct_linked_identities_with_the_same_label() {
        let column = ReflectedTableColumn::<()>::new("Name", "label").with_link("id");
        let make_row = |id: &str| Record {
            label: "Sample".into(),
            id: id.into(),
            credential: String::new(),
        };
        let first = group_by_column(&column, &make_row("first"), &DefaultReflectedTableSemantics);
        let second = group_by_column(
            &column,
            &make_row("second"),
            &DefaultReflectedTableSemantics,
        );
        assert_eq!(first.label, second.label);
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn group_identifier_keeps_same_name_apis_distinct_as_links_resolve() {
        #[derive(Facet)]
        struct ApiRow {
            name: String,
            client_id: String,
            object_id: Option<String>,
        }

        let column = ReflectedTableColumn::<()>::new("API", "name")
            .with_link("object_id")
            .with_identifier("client_id")
            .groupable();
        let mut row = ApiRow {
            name: "Shared API name".into(),
            client_id: "first application".into(),
            object_id: None,
        };
        let unresolved = group_by_column(&column, &row, &DefaultReflectedTableSemantics);
        row.object_id = Some("service principal".into());
        let resolved = group_by_column(&column, &row, &DefaultReflectedTableSemantics);
        assert_eq!(unresolved.id, resolved.id);
        row.client_id = "another application".into();
        let other_api = group_by_column(&column, &row, &DefaultReflectedTableSemantics);
        assert_eq!(resolved.label, other_api.label);
        assert_ne!(resolved.id, other_api.id);
    }

    #[test]
    fn collapsing_a_group_preserves_its_heading_and_excludes_its_rows_from_selection() {
        let mut alpha_ids = [Id::new("alpha tenant one"), Id::new("alpha tenant two")];
        alpha_ids.sort_by_key(|id| id.value());
        let [collapsed, expanded] = alpha_ids;
        let zulu = Id::new("zulu");
        let source = [
            (zulu, "Zulu", "four"),
            (expanded, "Alpha", "three"),
            (collapsed, "Alpha", "one"),
            (collapsed, "Alpha", "two"),
        ];
        let mut rows: Vec<_> = source.iter().map(|row| (Id::new(row.2), row)).collect();
        let table_id = Id::new("test-grouping");
        let mut frame = Context::default().run_ui(Default::default(), |ui| {
            ui.data_mut(|data| {
                data.insert_temp(
                    ReflectedTableGroupHeading::expansion_id(table_id, collapsed),
                    false,
                );
            });
            let headings = group_rows(
                ui,
                table_id,
                &mut rows,
                "label",
                ReflectedTableSort::INITIAL,
                &|row| ReflectedTableGroup {
                    id: row.0,
                    label: row.1.to_owned(),
                    field: None,
                },
            );
            assert_eq!(
                headings
                    .iter()
                    .map(|heading| (heading.group.id, heading.display_index, heading.count))
                    .collect::<Vec<_>>(),
                [(collapsed, 0, 2), (expanded, 1, 1), (zulu, 3, 1)]
            );
            assert_eq!(
                rows.iter().map(|(_, row)| row.2).collect::<Vec<_>>(),
                ["three", "four"]
            );
        });
        frame.textures_delta.clear();
    }

    #[test]
    fn sorting_the_grouped_column_reorders_group_headings_with_the_same_direction() {
        let source = ["Alpha-z", "Zulu-a"];
        let mut frame = Context::default().run_ui(Default::default(), |ui| {
            for (field, descending, expected) in [
                ("api_name", false, ["Zulu-a", "Alpha-z"]),
                ("api_name", true, ["Alpha-z", "Zulu-a"]),
                ("permission", false, ["Alpha-z", "Zulu-a"]),
            ] {
                let mut rows = source.map(|label| (Id::new(label), label)).to_vec();
                let headings = group_rows(
                    ui,
                    Id::new("permission-groups"),
                    &mut rows,
                    field,
                    ReflectedTableSort {
                        column: 0,
                        descending,
                        from_right: true,
                    },
                    &|label| ReflectedTableGroup {
                        id: Id::new(label),
                        label: (*label).to_owned(),
                        field: Some("api_name"),
                    },
                );
                assert_eq!(
                    headings
                        .iter()
                        .map(|heading| heading.group.label.as_str())
                        .collect::<Vec<_>>(),
                    expected
                );
            }
        });
        frame.textures_delta.clear();
    }

    #[test]
    fn column_manager_persists_visibility_order_and_timestamp_presentation() -> eyre::Result<()> {
        use crate::reflected_table_column_preference::ReflectedTableColumnPreference;

        #[derive(Facet)]
        struct TimedRow {
            name: String,
            finished_at: Timestamp,
        }

        let ts: Timestamp = "2026-12-24T06:00:00Z".parse()?;
        let rows = [TimedRow {
            name: "alpha".to_owned(),
            finished_at: ts,
        }];
        let columns = [
            ReflectedTableColumn::<()>::new("Name", "name"),
            ReflectedTableColumn::new("Finished", "finished_at")
                .with_key("finished_delta")
                .with_presentation(ReflectedValuePresentation::RelativeTime),
            ReflectedTableColumn::new("Timestamp", "finished_at")
                .with_key("finished_utc")
                .with_presentation(ReflectedValuePresentation::UtcDateTime),
        ];

        let context = Context::default();
        let table_key = "column-manager-test";
        let table_id = Id::new(table_key);
        let draw = || {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 260.0))),
                    ..Default::default()
                },
                |ui| {
                    ReflectedTable::new(table_key, &columns)
                        .without_selection()
                        .show_explorable(ui, &rows, |row| Id::new(&row.name), &mut HashMap::new());
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        let initial = draw();
        assert!(initial.iter().any(|t| t == "Columns"), "{initial:?}");
        assert!(
            initial.iter().any(|t| t == "2026-12-24T06:00:00Z"),
            "{initial:?}"
        );
        assert!(
            initial
                .iter()
                .any(|t| t.contains("ago") || t.contains("in ") || t == "just now"),
            "{initial:?}"
        );

        // Hide Name, put Timestamp first with JSON presentation, and verify rendering updates.
        ReflectedTableColumnsState::save(
            &context,
            table_id,
            &ReflectedTableColumnsState {
                columns: vec![
                    ReflectedTableColumnPreference {
                        key: "finished_utc".to_owned(),
                        visible: true,
                        presentation: ReflectedValuePresentation::Json,
                    },
                    ReflectedTableColumnPreference {
                        key: "finished_delta".to_owned(),
                        visible: true,
                        presentation: ReflectedValuePresentation::UtcDateTime,
                    },
                    ReflectedTableColumnPreference {
                        key: "name".to_owned(),
                        visible: false,
                        presentation: ReflectedValuePresentation::Auto,
                    },
                ],
            },
        );
        let updated = draw();
        assert!(updated.iter().any(|t| t == "Columns · 2/3"), "{updated:?}");
        assert!(
            !updated.iter().any(|t| t == "alpha"),
            "hidden column should not render: {updated:?}"
        );
        assert!(
            updated.iter().any(|t| t == "\"2026-12-24T06:00:00Z\""),
            "JSON presentation should quote timestamp: {updated:?}"
        );
        Ok(())
    }

    #[test]
    fn object_inspector_expands_row_into_rich_table_and_switches_to_json() {
        #[derive(Facet)]
        struct ChildSpec {
            tier: String,
        }

        #[derive(Facet)]
        struct OuterRow {
            id: String,
            spec: ChildSpec,
            #[facet(sensitive)]
            token: String,
        }

        let rows = [OuterRow {
            id: "row-1".to_owned(),
            spec: ChildSpec {
                tier: "Standard".to_owned(),
            },
            token: "secret-abc".to_owned(),
        }];
        let columns = [ReflectedTableColumn::<()>::new("ID", "id")];
        let context = Context::default();
        let table_key = "inspector-table-test";
        let table_id = Id::new(table_key);

        let draw = |events| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 420.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ReflectedTable::new(table_key, &columns)
                        .without_selection()
                        .with_object_inspector()
                        .show_explorable(ui, &rows, |row| Id::new(&row.id), &mut HashMap::new());
                },
            );
            output.textures_delta.clear();
            output
        };

        let collapsed = draw(vec![]);
        let expand_pos = collapsed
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
                Event::PointerMoved(expand_pos),
                Event::PointerButton {
                    pos: expand_pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        let expanded = draw(vec![]);
        let texts: Vec<_> = expanded
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Column"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Data type"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "ChildSpec"), "{texts:?}");
        assert!(
            texts.iter().any(|t| t.contains(r#"{"tier":"Standard"}"#)),
            "{texts:?}"
        );
        assert!(texts.iter().any(|t| t == "Redacted"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("secret-abc")), "{texts:?}");

        // Switch expanded inspector to JSON view.
        ReflectedObjectInspector::save_format(&context, table_id, ReflectedObjectFormat::Json);
        let json_frame = draw(vec![]);
        let json_texts: Vec<_> = json_frame
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            json_texts
                .iter()
                .any(|t| t.contains("\"tier\": \"Standard\"")),
            "{json_texts:?}"
        );
        assert!(
            !json_texts.iter().any(|t| t.contains("secret-abc")),
            "{json_texts:?}"
        );
    }
}
