use crate::AzureDevOpsBuildLogId;
use crate::AzureDevOpsReferenceLinkUrl;
use arbitrary::Arbitrary;
use facet::Facet;

/// An embedded reference to build logs.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#buildlogreference)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildLogReference {
    pub id: AzureDevOpsBuildLogId,
    pub r#type: Option<String>,
    pub url: Option<AzureDevOpsReferenceLinkUrl>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildLogReference);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildLogReference);
