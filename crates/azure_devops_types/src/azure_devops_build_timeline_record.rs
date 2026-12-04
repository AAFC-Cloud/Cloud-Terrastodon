use crate::AzureDevOpsAgentPoolQueueId;
use crate::AzureDevOpsBuildLogReference;
use crate::AzureDevOpsBuildTimelineAttempt;
use crate::AzureDevOpsBuildTimelineIssue;
use crate::AzureDevOpsBuildTimelineRecordId;
use crate::AzureDevOpsBuildTimelineReference;
use crate::AzureDevOpsBuildTimelineResult;
use crate::AzureDevOpsBuildTimelineState;
use crate::AzureDevOpsBuildTimelineTaskReference;
use crate::AzureDevOpsReferenceLinkUrl;
use crate::AzureDevOpsReferenceLinks;
use crate::azure_devops_build_timeline_last_modified_proxy::AzureDevOpsBuildTimelineLastModifiedProxy;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;

/// One stage, job, task, or other operation in a build timeline.
/// [Azure DevOps TimelineRecord 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timelinerecord)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildTimelineRecord {
    pub id: AzureDevOpsBuildTimelineRecordId,
    pub parent_id: Option<AzureDevOpsBuildTimelineRecordId>,
    pub name: String,
    /// Azure DevOps describes record type as an open string, such as Stage, Job, or Task.
    pub r#type: String,
    pub identifier: Option<String>,
    pub current_operation: Option<String>,
    pub start_time: Option<Timestamp>,
    pub finish_time: Option<Timestamp>,
    pub percent_complete: Option<i32>,
    pub state: AzureDevOpsBuildTimelineState,
    pub result: Option<AzureDevOpsBuildTimelineResult>,
    pub result_code: Option<String>,
    pub change_id: Option<i32>,
    #[facet(default, proxy = AzureDevOpsBuildTimelineLastModifiedProxy)]
    pub last_modified: Option<Timestamp>,
    pub worker_name: Option<String>,
    pub order: Option<i32>,
    pub details: Option<AzureDevOpsBuildTimelineReference>,
    pub log: Option<AzureDevOpsBuildLogReference>,
    pub task: Option<AzureDevOpsBuildTimelineTaskReference>,
    pub error_count: Option<i32>,
    pub warning_count: Option<i32>,
    pub issues: Option<Vec<AzureDevOpsBuildTimelineIssue>>,
    pub attempt: Option<i32>,
    pub previous_attempts: Option<Vec<AzureDevOpsBuildTimelineAttempt>>,
    pub queue_id: Option<AzureDevOpsAgentPoolQueueId>,
    /// Supplemental [Microsoft SDK](https://github.com/microsoft/azure-devops-node-api/blob/master/api/interfaces/BuildInterfaces.ts) includes this field.
    pub ref_name: Option<String>,
    #[facet(rename = "_links")]
    pub links: Option<AzureDevOpsReferenceLinks>,
    pub url: Option<AzureDevOpsReferenceLinkUrl>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineRecord);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineRecord);
