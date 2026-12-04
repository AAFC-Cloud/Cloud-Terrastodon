use crate::AzureDevOpsBuildYamlFilename;
use crate::AzureDevOpsGitBranchName;
use crate::AzureDevOpsRepoId;
use arbitrary::Arbitrary;
use facet::Facet;

/// The repository source of a build definition's YAML, as read through
/// [Git Items Get 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
pub struct AzureDevOpsBuildDefinitionYaml {
    pub repository_id: AzureDevOpsRepoId,
    pub path: AzureDevOpsBuildYamlFilename,
    /// Absent when the repository's default branch selected the source.
    pub branch: Option<AzureDevOpsGitBranchName>,
    pub content: String,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionYaml);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionYaml);
