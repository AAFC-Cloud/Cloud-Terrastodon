use crate::AzureDevOpsBuildTaskDefinitionId;
use arbitrary::Arbitrary;
use facet::Facet;

/// References the task definition used by a build timeline record.
/// [Azure DevOps TaskReference 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#taskreference)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildTimelineTaskReference {
    pub id: Option<AzureDevOpsBuildTaskDefinitionId>,
    pub name: Option<String>,
    pub version: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineTaskReference);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineTaskReference);
