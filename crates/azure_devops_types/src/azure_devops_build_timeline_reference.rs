use crate::AzureDevOpsBuildTimelineId;
use crate::AzureDevOpsReferenceLinkUrl;
use arbitrary::Arbitrary;
use facet::Facet;

/// References a sub-timeline associated with a build record.
/// [Azure DevOps TimelineReference 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timelinereference)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildTimelineReference {
    pub id: AzureDevOpsBuildTimelineId,
    pub change_id: Option<i32>,
    pub url: Option<AzureDevOpsReferenceLinkUrl>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineReference);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineReference);
