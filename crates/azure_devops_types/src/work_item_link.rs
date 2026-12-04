use crate::AzureDevOpsWorkItemRelationTypeName;
use crate::WorkItemReference;
use arbitrary::Arbitrary;
use facet::Facet;

/// [A link between work items](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/get-backlog-level-work-items?view=azure-devops-rest-7.1#workitemlink).
#[derive(Debug, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct WorkItemLink {
    /// The type of link (optional).
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub rel: Option<AzureDevOpsWorkItemRelationTypeName>,
    /// The source work item (optional).
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub source: Option<WorkItemReference>,
    /// The target work item.
    pub target: WorkItemReference,
}
