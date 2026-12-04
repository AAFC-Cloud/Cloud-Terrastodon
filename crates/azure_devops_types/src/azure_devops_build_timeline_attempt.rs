use crate::AzureDevOpsBuildTimelineId;
use crate::AzureDevOpsBuildTimelineRecordId;
use arbitrary::Arbitrary;
use facet::Facet;

/// Identifies a previous attempt of a build timeline record.
/// [Azure DevOps TimelineAttempt 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timelineattempt)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildTimelineAttempt {
    pub attempt: i32,
    pub record_id: AzureDevOpsBuildTimelineRecordId,
    pub timeline_id: AzureDevOpsBuildTimelineId,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineAttempt);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineAttempt);
