use crate::AzureDevOpsReferenceLinkUrl;
use crate::AzureDevOpsWorkItemType;
use arbitrary::Arbitrary;
use facet::Facet;

/// [Work item type reference](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/list?view=azure-devops-rest-7.1#workitemtypereference) in a backlog level's configuration.
#[derive(Debug, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBacklogWorkItemTypeReference {
    pub name: AzureDevOpsWorkItemType,
    pub url: AzureDevOpsReferenceLinkUrl,
}
