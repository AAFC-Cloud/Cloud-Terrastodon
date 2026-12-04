use crate::AzureDevOpsBacklogColumn;
use crate::AzureDevOpsBacklogId;
use crate::AzureDevOpsBacklogType;
use crate::AzureDevOpsBacklogWorkItemTypeReference;
use crate::WorkItemFieldReference;
use arbitrary::Arbitrary;
use facet::Facet;

/// [Backlog level configuration](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/list?view=azure-devops-rest-7.1#backloglevelconfiguration).
#[derive(Debug, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBacklogLevel {
    pub id: AzureDevOpsBacklogId,
    pub name: String,
    pub add_panel_fields: Vec<WorkItemFieldReference>,
    pub column_fields: Vec<AzureDevOpsBacklogColumn>,
    pub default_work_item_type: AzureDevOpsBacklogWorkItemTypeReference,
    pub work_item_types: Vec<AzureDevOpsBacklogWorkItemTypeReference>,
    pub work_item_count_limit: i32,
    pub rank: i32,
    pub is_hidden: bool,
    pub color: String,
    #[facet(rename = "type")]
    pub backlog_type: AzureDevOpsBacklogType,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBacklogLevel);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBacklogLevel);
