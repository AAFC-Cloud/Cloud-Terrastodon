use crate::AzureDevOpsIdentityReference;
use crate::AzureDevOpsReferenceLinks;
use facet::Facet;

/// Branch reference from the [Git Refs 7.1 API](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/refs/list?view=azure-devops-rest-7.1#gitref).
/// The branch listing requests heads with no commit statuses or peeled tags.
#[derive(Debug, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsGitBranchRef {
    /// The service returns a fully qualified reference such as `refs/heads/main`.
    pub name: String,
    pub object_id: String,
    pub creator: Option<AzureDevOpsIdentityReference>,
    pub is_locked: Option<bool>,
    pub is_locked_by: Option<AzureDevOpsIdentityReference>,
    #[facet(rename = "_links")]
    pub links: Option<AzureDevOpsReferenceLinks>,
    /// API-generated self link including the Git Refs filter.
    pub url: Option<String>,
}
