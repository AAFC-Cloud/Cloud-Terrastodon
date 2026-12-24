use super::azure_devops_work_item_tree_node::AzureDevOpsWorkItemTreeNode;
use crate::azure_devops_work_item_row::AzureDevOpsWorkItemRow;
use crate::azure_devops_work_item_table_ui::WORK_ITEM_FIELDS;
use crate::reflected_table_sort::ReflectedTableSort;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;

/// A filtered work item forest whose siblings share one sort order.
pub(super) struct AzureDevOpsWorkItemTree<'a> {
    children: HashMap<Option<AzureDevOpsWorkItemId>, Vec<&'a AzureDevOpsWorkItemRow>>,
    matches: HashSet<AzureDevOpsWorkItemId>,
}

impl<'a> AzureDevOpsWorkItemTree<'a> {
    pub fn missing_parents(rows: &[AzureDevOpsWorkItemRow]) -> Vec<AzureDevOpsWorkItemId> {
        let present: HashSet<_> = rows.iter().map(|row| row.item.id).collect();
        rows.iter()
            .filter_map(|row| row.item.fields.parent)
            .filter(|parent| !present.contains(parent))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn new(
        items: &'a [AzureDevOpsWorkItemRow],
        ancestors: &'a [AzureDevOpsWorkItemRow],
        search: &str,
        sort: ReflectedTableSort,
    ) -> Self {
        let lookup: HashMap<_, _> = ancestors
            .iter()
            .chain(items)
            .map(|row| (row.item.id, row))
            .collect();
        let search = search.trim().to_lowercase();
        let matches: HashSet<_> = items
            .iter()
            .filter(|row| {
                search.is_empty()
                    || WORK_ITEM_FIELDS.iter().any(|(_, field)| {
                        ReflectedValue::new(*row)
                            .column(field)
                            .and_then(ReflectedValueCloudExt::cloud_table_text)
                            .is_some_and(|text| text.to_lowercase().contains(&search))
                    })
            })
            .map(|row| row.item.id)
            .collect();
        let mut parents = HashMap::new();
        for item in items.iter().filter(|row| matches.contains(&row.item.id)) {
            let mut path = HashSet::new();
            let mut row = item;
            loop {
                let id = row.item.id;
                if !path.insert(id) {
                    // A listing snapshot and its later ancestor read can disagree
                    // about a recently moved item. Cut the cycle at this row.
                    parents.insert(id, None);
                    break;
                }
                if parents.contains_key(&id) {
                    break;
                }
                let parent = row
                    .item
                    .fields
                    .parent
                    .and_then(|id| lookup.get(&id).copied());
                parents.insert(id, parent.map(|row| row.item.id));
                let Some(parent) = parent else {
                    break;
                };
                row = parent;
            }
        }
        let mut children = HashMap::<_, Vec<_>>::new();
        for (id, parent) in parents {
            if let Some(&row) = lookup.get(&id) {
                children.entry(parent).or_default().push(row);
            }
        }
        let field = WORK_ITEM_FIELDS
            .get(sort.column)
            .map_or(WORK_ITEM_FIELDS[0].1, |(_, field)| field);
        for siblings in children.values_mut() {
            siblings.sort_by_cached_key(|row| {
                let cell = ReflectedValue::new(*row).column(field);
                let key = cell.map(|cell| {
                    if sort.from_right {
                        (
                            None,
                            cell.cloud_table_text()
                                .map_or_else(String::new, |text| sort.text_key(&text)),
                        )
                    } else {
                        cell.cloud_table_sort_key()
                    }
                });
                (key, row.item.id)
            });
            if sort.descending {
                siblings.reverse();
            }
        }
        Self { children, matches }
    }

    pub fn matching_count(&self) -> usize {
        self.matches.len()
    }

    pub fn visible(
        &self,
        expanded: &HashSet<AzureDevOpsWorkItemId>,
        reveal_matches: bool,
    ) -> Vec<AzureDevOpsWorkItemTreeNode<'a>> {
        let mut pending: Vec<_> = self
            .children
            .get(&None)
            .into_iter()
            .flatten()
            .rev()
            .map(|&root| (root, 0))
            .collect();
        let mut nodes = Vec::new();
        while let Some((row, depth)) = pending.pop() {
            let children = self.children.get(&Some(row.item.id));
            nodes.push(AzureDevOpsWorkItemTreeNode {
                row,
                depth,
                has_children: children.is_some(),
                context: !self.matches.contains(&row.item.id),
            });
            if let Some(children) = children
                && (reveal_matches || expanded.contains(&row.item.id))
            {
                pending.extend(children.iter().rev().map(|&child| (child, depth + 1)));
            }
        }
        nodes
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
    fn matching_children_retain_older_ancestors_and_sort_only_within_their_parent() {
        let items = [
            row(13, Some(11), "Needle Z"),
            row(12, Some(11), "Needle A"),
            row(14, Some(11), "Other"),
        ];
        let ancestors = [row(11, Some(10), "Feature"), row(10, None, "Epic")];
        let tree = AzureDevOpsWorkItemTree::new(
            &items,
            &ancestors,
            "needle",
            ReflectedTableSort {
                column: 1,
                descending: true,
                ..ReflectedTableSort::INITIAL
            },
        );
        let closed = HashSet::new();
        assert_eq!(tree.matching_count(), 2);
        assert_eq!(tree.visible(&closed, false).len(), 1);
        let visible = tree.visible(&closed, true);
        assert_eq!(
            visible
                .iter()
                .map(|node| (node.row.item.id.get(), node.depth, node.context))
                .collect::<Vec<_>>(),
            [(10, 0, true), (11, 1, true), (13, 2, false), (12, 2, false)],
        );
    }

    #[test]
    fn inaccessible_parent_does_not_hide_child_and_inconsistent_snapshots_do_not_loop() {
        let items = [row(1, Some(2), "Recent"), row(3, Some(4), "Orphaned")];
        let ancestors = [row(2, Some(1), "Older")];
        let tree =
            AzureDevOpsWorkItemTree::new(&items, &ancestors, "", ReflectedTableSort::INITIAL);
        let visible = tree.visible(&HashSet::new(), true);
        assert_eq!(visible.len(), 3);
        assert!(
            visible
                .iter()
                .any(|node| node.row.item.id.get() == 3 && node.depth == 0)
        );
    }
}
