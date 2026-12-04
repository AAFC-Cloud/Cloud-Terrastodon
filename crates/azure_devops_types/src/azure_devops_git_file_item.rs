use crate::AzureDevOpsGitFilePath;
use crate::AzureDevOpsGitObjectType;
use crate::AzureDevOpsReferenceLinks;
use arbitrary::Arbitrary;
use facet::Facet;

/// One file returned by [Git Items Get 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1#gititem).
/// The request asks for inline text with no content metadata or recent-change projection.
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsGitFileItem {
    pub path: AzureDevOpsGitFilePath,
    pub content: Option<String>,
    pub commit_id: String,
    pub object_id: String,
    pub git_object_type: AzureDevOpsGitObjectType,
    pub is_folder: Option<bool>,
    pub is_sym_link: Option<bool>,
    pub original_object_id: Option<String>,
    /// API-generated self link including the Git Items request options.
    pub url: Option<String>,
    #[facet(rename = "_links")]
    pub links: Option<AzureDevOpsReferenceLinks>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGitFileItem);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGitFileItem);
