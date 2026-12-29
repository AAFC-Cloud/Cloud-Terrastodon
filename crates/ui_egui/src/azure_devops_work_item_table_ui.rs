use crate::azure_devops_work_item_row::AzureDevOpsWorkItemRow;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_ui_shell::reflected_table_hierarchy::ReflectedTableHierarchy;
use eframe::egui::Id;
use eframe::egui::Ui;
use std::collections::HashMap;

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
    let key_of = |row: &AzureDevOpsWorkItemRow| row.item.id.get().to_string();
    let parent_key_of = |row: &AzureDevOpsWorkItemRow| {
        row.item
            .fields
            .parent
            .map(|parent| parent.get().to_string())
    };
    let hierarchy = ReflectedTableHierarchy::new(WORK_ITEM_FIELDS[1].1, &key_of, &parent_key_of)
        .with_ancestors(ancestors);
    ReflectedTable::new(id, &WORK_ITEM_COLUMNS)
        .initially_descending()
        .with_search_hint("Search work items")
        .with_result_count()
        .show_explorable_tree(ui, rows, &hierarchy, |row| id.with(row.item.id), checked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
    use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFields;
    use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use std::sync::Arc;

    fn sample_row(id: i32, parent: Option<i32>, title: &str) -> AzureDevOpsWorkItemRow {
        AzureDevOpsWorkItemRow::new(
            &"example".parse().unwrap(),
            "00000000-0000-0000-0000-000000000001".parse().unwrap(),
            Arc::new(AzureDevOpsWorkItem {
                id: AzureDevOpsWorkItemId::new(id).unwrap(),
                rev: 1,
                url: format!("https://dev.azure.com/example/_apis/wit/workitems/{id}")
                    .parse()
                    .unwrap(),
                fields: AzureDevOpsWorkItemFields {
                    title: Some(title.to_owned()),
                    parent: parent.map(|id| AzureDevOpsWorkItemId::new(id).unwrap()),
                    ..Default::default()
                },
                relations: None,
                links: None,
                comment_version_ref: None,
                multiline_fields_format: Default::default(),
            }),
        )
    }

    #[test]
    fn tree_work_items_renders_hierarchy_controls_and_ancestor_context() {
        let items = [
            sample_row(13, Some(11), "Needle Z"),
            sample_row(12, Some(11), "Needle A"),
        ];
        let ancestors = [
            sample_row(11, Some(10), "Parent Feature"),
            sample_row(10, None, "Root Epic"),
        ];
        let ctx = Context::default();
        let table_id = Id::new("work-items-tree-test");
        let mut checked = HashMap::new();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(820.0, 420.0))),
                ..Default::default()
            },
            |ui| {
                // Seed search so the entire Epic -> Feature -> Needle chain reveals automatically.
                ReflectedTable::new(table_id, &WORK_ITEM_COLUMNS)
                    .set_search_text(ui, "needle".to_owned());
                let _ = show_tree_work_items(ui, table_id, &items, &ancestors, &mut checked);
            },
        );
        output.textures_delta.clear();
        let texts: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Root Epic"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Parent Feature"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Needle Z"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Needle A"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "+"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "−"), "{texts:?}");
    }
}
