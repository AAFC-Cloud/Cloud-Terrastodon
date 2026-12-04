use crate::WorkItemLink;
use facet::Facet;

/// [Links returned for work items in a team backlog level](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/get-backlog-level-work-items?view=azure-devops-rest-7.1#backloglevelworkitems).
#[derive(Debug, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBacklogWorkItemLinks {
    pub work_items: Vec<WorkItemLink>,
}
