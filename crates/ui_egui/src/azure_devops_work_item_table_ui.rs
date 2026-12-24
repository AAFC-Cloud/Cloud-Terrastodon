use crate::azure_devops_work_item_row::AzureDevOpsWorkItemRow;
use crate::azure_devops_work_item_tree::AzureDevOpsWorkItemTree;
use crate::inventory_table::show_inventory_result_count;
use crate::inventory_table::show_inventory_table;
use crate::portal_search::portal_search_with_id;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::response_tooltip::ResponseTooltip;
use crate::table_row_background::TableRowBackground;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use eframe::egui::Button;
use eframe::egui::Checkbox;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use egui_extras::Column;
use std::collections::HashMap;
use std::collections::HashSet;
use teamy_tracing::gui::escape_display;

pub(crate) const WORK_ITEM_FIELDS: [(&str, &str); 5] = [
    ("Changed (UTC)", "item.fields.changed_date"),
    ("Title", "item.fields.title"),
    ("Type", "item.fields.work_item_type"),
    ("State", "item.fields.state"),
    ("ID", "item.id"),
];

const WORK_ITEM_COLUMNS: [ReflectedTableColumn; 5] = [
    ReflectedTableColumn::new(WORK_ITEM_FIELDS[0].0, WORK_ITEM_FIELDS[0].1).with_width(168.0),
    ReflectedTableColumn::new(WORK_ITEM_FIELDS[1].0, WORK_ITEM_FIELDS[1].1)
        .with_identifier("item.id")
        .with_link("target"),
    ReflectedTableColumn::new(WORK_ITEM_FIELDS[2].0, WORK_ITEM_FIELDS[2].1)
        .with_width(126.0)
        .groupable(),
    ReflectedTableColumn::new(WORK_ITEM_FIELDS[3].0, WORK_ITEM_FIELDS[3].1)
        .with_width(126.0)
        .groupable(),
    ReflectedTableColumn::new(WORK_ITEM_FIELDS[4].0, WORK_ITEM_FIELDS[4].1).with_width(100.0),
];

pub(crate) fn show_flat_work_items(
    ui: &mut Ui,
    id: Id,
    rows: &[AzureDevOpsWorkItemRow],
    checked: &mut HashMap<Id, bool>,
) -> Option<PortalTabOpen> {
    ReflectedTable::new(id, &WORK_ITEM_COLUMNS)
        .initially_descending()
        .with_search_hint("Search work items")
        .with_result_count()
        .show_explorable(ui, rows, |row| id.with(row.item.id), checked)
}

pub(crate) fn show_tree_work_items(
    ui: &mut Ui,
    id: Id,
    rows: &[AzureDevOpsWorkItemRow],
    ancestors: &[AzureDevOpsWorkItemRow],
    checked: &mut HashMap<Id, bool>,
) -> Option<PortalTabOpen> {
    let search_id = id.with("tree-search");
    let expanded_id = id.with("expanded");
    let sort_id = id.with("tree-sort");
    let anchor_id = id.with("tree-selection-anchor");
    let (mut search, mut expanded, mut sort) = ui.data_mut(|data| {
        (
            data.remove_temp::<String>(search_id).unwrap_or_default(),
            data.remove_temp::<HashSet<AzureDevOpsWorkItemId>>(expanded_id)
                .unwrap_or_default(),
            data.get_temp::<ReflectedTableSort>(sort_id)
                .unwrap_or(ReflectedTableSort {
                    descending: true,
                    ..ReflectedTableSort::INITIAL
                }),
        )
    });
    let (visible, shown, reveal_matches) = ui
        .horizontal_wrapped(|ui| {
            portal_search_with_id(ui, search_id, &mut search, "Search work items", 230.0);
            let reveal_matches = !search.trim().is_empty();
            let tree = AzureDevOpsWorkItemTree::new(rows, ancestors, &search, sort);
            let visible = tree.visible(&expanded, reveal_matches);
            let shallowest_closed = visible
                .iter()
                .filter(|node| node.has_children && !expanded.contains(&node.row.item.id))
                .map(|node| node.depth)
                .min();
            let deepest_open = visible
                .iter()
                .filter(|node| node.has_children && expanded.contains(&node.row.item.id))
                .map(|node| node.depth)
                .max();
            if ui
                .add_enabled(
                    !reveal_matches && shallowest_closed.is_some(),
                    Button::new("Expand one level"),
                )
                .clicked()
            {
                for node in &visible {
                    if node.has_children && Some(node.depth) == shallowest_closed {
                        expanded.insert(node.row.item.id);
                    }
                }
                ui.ctx().request_repaint();
            }
            if ui
                .add_enabled(
                    !reveal_matches && deepest_open.is_some(),
                    Button::new("Collapse one level"),
                )
                .clicked()
            {
                for node in &visible {
                    if Some(node.depth) == deepest_open {
                        expanded.remove(&node.row.item.id);
                    }
                }
                ui.ctx().request_repaint();
            }
            (visible, tree.matching_count(), reveal_matches)
        })
        .inner;
    show_inventory_result_count(ui, id.with("tree-results"), shown, rows.len());
    let mut open = None;
    let mut selection = None;
    let height = ui.available_height();
    ScrollArea::horizontal()
        .id_salt(id.with("tree-overflow"))
        .show(ui, |ui| {
            ui.set_min_width(
                40.0 + WORK_ITEM_COLUMNS
                    .iter()
                    .map(ReflectedTableColumn::initial_width)
                    .sum::<f32>(),
            );
            show_inventory_table(ui, |table| {
                let mut table = table
                    .id_salt(id.with("tree-table"))
                    .max_scroll_height((height - 28.0).max(0.0))
                    .column(Column::exact(32.0).resizable(false));
                for column in &WORK_ITEM_COLUMNS {
                    table = table.column(column.layout());
                }
                table
                    .header(28.0, |mut header| {
                        header.col(|ui| {
                            let selected = visible
                                .iter()
                                .filter(|node| {
                                    !node.context
                                        && checked.get(&id.with(node.row.item.id)) == Some(&true)
                                })
                                .count();
                            let selectable = visible.iter().filter(|node| !node.context).count();
                            let mut all = selectable > 0 && selected == selectable;
                            let indeterminate = selected != 0 && !all;
                            if ui
                                .add(Checkbox::without_text(&mut all).indeterminate(indeterminate))
                                .tooltip_above("Select visible work items")
                                .changed()
                            {
                                for node in visible.iter().filter(|node| !node.context) {
                                    checked.insert(id.with(node.row.item.id), all);
                                }
                                ui.data_mut(|data| data.remove::<Id>(anchor_id));
                            }
                        });
                        for (column, (label, _)) in WORK_ITEM_FIELDS.iter().enumerate() {
                            header.col(|ui| sort.show_column_header(ui, label, column, sort_id));
                        }
                    })
                    .body(|mut body| {
                        let background = TableRowBackground::new(&mut body);
                        body.rows(29.0, visible.len(), |mut display_row| {
                            let index = display_row.index();
                            let node = &visible[index];
                            let row_id = id.with(node.row.item.id);
                            let mut is_checked =
                                !node.context && checked.get(&row_id) == Some(&true);
                            background.first_cell(&mut display_row, |ui| {
                                if !node.context
                                    && ui
                                        .add(Checkbox::without_text(&mut is_checked))
                                        .tooltip_above("Select work item")
                                        .changed()
                                {
                                    selection = Some((index, is_checked));
                                }
                                is_checked
                            });
                            let reflected = ReflectedValue::new(node.row);
                            for (_, field) in WORK_ITEM_FIELDS {
                                display_row.col(|ui| {
                                    let text = reflected
                                        .column(field)
                                        .and_then(ReflectedValueCloudExt::cloud_table_text)
                                        .map_or_else(
                                            || "—".to_owned(),
                                            |value| escape_display(&value),
                                        );
                                    if field == WORK_ITEM_FIELDS[1].1 {
                                        ui.add_space(
                                            (node.depth as f32 * 14.0)
                                                .min(ui.available_width() * 0.55),
                                        );
                                        if node.has_children {
                                            let is_expanded = reveal_matches
                                                || expanded.contains(&node.row.item.id);
                                            if ui
                                                .add_enabled(
                                                    !reveal_matches,
                                                    Button::new(if is_expanded {
                                                        "▾"
                                                    } else {
                                                        "▸"
                                                    })
                                                    .frame(false),
                                                )
                                                .tooltip_above(if is_expanded {
                                                    "Collapse children"
                                                } else {
                                                    "Expand children"
                                                })
                                                .clicked()
                                            {
                                                if is_expanded {
                                                    expanded.remove(&node.row.item.id);
                                                } else {
                                                    expanded.insert(node.row.item.id);
                                                }
                                                ui.ctx().request_repaint();
                                            }
                                        } else {
                                            ui.add_space(17.0);
                                        }
                                        let color = if node.context {
                                            ui.visuals().weak_text_color()
                                        } else {
                                            ui.visuals().hyperlink_color
                                        };
                                        let response = ui.add(
                                            Button::new(RichText::new(text).color(color))
                                                .frame(false)
                                                .truncate(),
                                        );
                                        let response = if node.context {
                                            response.tooltip_above("Ancestor shown for context")
                                        } else {
                                            response
                                        };
                                        if let Some(destination) =
                                            PortalTabOpen::from_response(&response, || {
                                                node.row.target.clone()
                                            })
                                        {
                                            open = Some(destination);
                                        }
                                    } else {
                                        ui.add(Label::new(text).truncate());
                                    }
                                });
                            }
                        });
                    });
            });
        });
    if let Some((index, is_checked)) = selection {
        let anchor = ui
            .input(|input| input.modifiers.shift)
            .then(|| ui.data(|data| data.get_temp::<Id>(anchor_id)))
            .flatten()
            .and_then(|anchor| {
                visible
                    .iter()
                    .position(|node| anchor == id.with(node.row.item.id))
            });
        let start = anchor.unwrap_or(index);
        for node in &visible[start.min(index)..=start.max(index)] {
            if !node.context {
                checked.insert(id.with(node.row.item.id), is_checked);
            }
        }
        if anchor.is_none() {
            ui.data_mut(|data| data.insert_temp(anchor_id, id.with(visible[index].row.item.id)));
        }
        ui.ctx().request_repaint();
    }
    ui.data_mut(|data| {
        data.insert_temp(search_id, search);
        data.insert_temp(expanded_id, expanded);
    });
    open
}
