use crate::azure_devops_work_item_row::AzureDevOpsWorkItemRow;

/// One visible work item in the hierarchical table.
pub(super) struct AzureDevOpsWorkItemTreeNode<'a> {
    pub row: &'a AzureDevOpsWorkItemRow,
    pub depth: usize,
    pub has_children: bool,
    pub context: bool,
}
