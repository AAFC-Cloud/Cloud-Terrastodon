use crate::azure_devops_work_item_row::AzureDevOpsWorkItemRow;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use std::collections::BTreeSet;
use std::collections::HashSet;

/// Ancestor discovery helpers for Azure DevOps work item hierarchies rendered through
/// [`crate::reflected_table::ReflectedTable::show_explorable_tree`].
pub(super) struct AzureDevOpsWorkItemTree;

impl AzureDevOpsWorkItemTree {
    /// Identify parent work item IDs referenced by `rows` that are not yet present in `rows`.
    pub fn missing_parents(rows: &[AzureDevOpsWorkItemRow]) -> Vec<AzureDevOpsWorkItemId> {
        let present: HashSet<_> = rows.iter().map(|row| row.item.id).collect();
        rows.iter()
            .filter_map(|row| row.item.fields.parent)
            .filter(|parent| !present.contains(parent))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
    use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFields;
    use std::sync::Arc;

    fn row(id: i32, parent: Option<i32>, title: &str) -> AzureDevOpsWorkItemRow {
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
    fn missing_parents_collects_unique_sorted_external_parent_ids() {
        let rows = [
            row(13, Some(11), "Child B"),
            row(12, Some(11), "Child A"),
            row(11, Some(10), "Feature"),
            row(14, Some(5), "Other"),
        ];
        assert_eq!(
            AzureDevOpsWorkItemTree::missing_parents(&rows)
                .into_iter()
                .map(AzureDevOpsWorkItemId::get)
                .collect::<Vec<_>>(),
            [5, 10]
        );
    }
}
