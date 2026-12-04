use crate::AzureDevOpsWorkItemId;
use arbitrary::Arbitrary;
use facet::Facet;

/// [Reference to a work item](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/get-backlog-level-work-items?view=azure-devops-rest-7.1#workitemreference).
#[derive(Debug, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct WorkItemReference {
    /// Work item ID.
    pub id: AzureDevOpsWorkItemId,
    /// REST API URL of the resource. Backlog membership links can omit it.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub url: Option<String>,
}
