use crate::WorkItemFieldReference;
use arbitrary::Arbitrary;
use facet::Facet;

/// A column in Azure DevOps' [default backlog layout](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/list?view=azure-devops-rest-7.1#backlogcolumn).
#[derive(Debug, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBacklogColumn {
    pub column_field_reference: WorkItemFieldReference,
    pub width: i32,
}
