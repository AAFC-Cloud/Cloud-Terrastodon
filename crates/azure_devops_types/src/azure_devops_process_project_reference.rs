use crate::AzureDevOpsProjectId;
use crate::AzureDevOpsProjectName;
use crate::AzureDevOpsProjectUri;
use arbitrary::Arbitrary;
use facet::Facet;

/// Project membership returned by the [process inventory's projects expansion](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/processes/list?view=azure-devops-rest-7.1#projectreference).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsProcessProjectReference {
    pub id: AzureDevOpsProjectId,
    pub name: AzureDevOpsProjectName,
    pub description: Option<String>,
    #[facet(rename = "url")]
    pub uri: AzureDevOpsProjectUri,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProcessProjectReference);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsProcessProjectReference);
