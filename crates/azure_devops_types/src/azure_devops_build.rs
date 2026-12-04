#![allow(
    deprecated,
    reason = "Facet and other derives still describe the legacy queue property"
)]

use crate::AzureDevOpsAgentPoolQueue;
use crate::AzureDevOpsBuildAgentSpecification;
use crate::AzureDevOpsBuildController;
use crate::AzureDevOpsBuildDefinitionSummary;
use crate::AzureDevOpsBuildDemand;
use crate::AzureDevOpsBuildId;
use crate::AzureDevOpsBuildLogReference;
use crate::AzureDevOpsBuildNumber;
use crate::AzureDevOpsBuildQueueOptions;
use crate::AzureDevOpsBuildQueuePriority;
use crate::AzureDevOpsBuildReason;
use crate::AzureDevOpsBuildRepository;
use crate::AzureDevOpsBuildRequestValidation;
use crate::AzureDevOpsBuildResult;
use crate::AzureDevOpsBuildStatus;
use crate::AzureDevOpsBuildUrl;
use crate::AzureDevOpsIdentityReference;
use crate::AzureDevOpsOrchestrationPlanReference;
use crate::AzureDevOpsProjectReference;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::ArbitraryJson;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// A build returned by Azure DevOps. Typed response status/result vocabularies
/// preserve unknown server values without losing their wire spelling.
/// Properties are required unless documented or observed to be omitted.
///
/// See Microsoft's [Build schema](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#build).
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuild {
    pub id: AzureDevOpsBuildId,
    pub build_number: AzureDevOpsBuildNumber,
    pub status: AzureDevOpsBuildStatus,
    /// A queued or running build may not yet have a result.
    pub result: Option<AzureDevOpsBuildResult>,
    pub definition: AzureDevOpsBuildDefinitionSummary,
    pub project: AzureDevOpsProjectReference,
    pub source_branch: String,
    pub source_version: String,
    pub queue_time: Timestamp,
    /// Absent when the build has not started.
    pub start_time: Option<Timestamp>,
    /// Absent when the build has not completed.
    pub finish_time: Option<Timestamp>,
    pub url: AzureDevOpsBuildUrl,
    #[facet(rename = "_links")]
    pub links: ArbitraryJson,
    /// Whether the build is retained indefinitely. Build-list responses can omit
    /// this property; absence is distinct from an explicit `false` value.
    pub keep_forever: Option<bool>,
    pub retained_by_release: bool,
    /// The build snapshot embedded by `includeLatestBuilds` can omit this flag.
    pub deleted: Option<bool>,
    pub agent_specification: Option<AzureDevOpsBuildAgentSpecification>,
    pub append_commit_message_to_run_name: Option<bool>,
    pub build_number_revision: Option<i32>,
    pub controller: Option<AzureDevOpsBuildController>,
    pub deleted_by: Option<AzureDevOpsIdentityReference>,
    pub deleted_date: Option<Timestamp>,
    pub deleted_reason: Option<String>,
    pub demands: Option<Vec<AzureDevOpsBuildDemand>>,
    pub last_changed_by: Option<AzureDevOpsIdentityReference>,
    pub last_changed_date: Option<Timestamp>,
    pub logs: Option<AzureDevOpsBuildLogReference>,
    pub orchestration_plan: Option<AzureDevOpsOrchestrationPlanReference>,
    #[facet(sensitive)]
    pub parameters: Option<String>,
    pub plans: Option<Vec<AzureDevOpsOrchestrationPlanReference>>,
    pub priority: Option<AzureDevOpsBuildQueuePriority>,
    /// The service's open PropertiesCollection.
    pub properties: Option<ArbitraryJson>,
    /// User-defined build quality for legacy XAML builds.
    pub quality: Option<String>,
    #[deprecated(
        note = "Use the build's individual job queues; this queue does not correspond to them"
    )]
    pub queue: Option<AzureDevOpsAgentPoolQueue>,
    pub queue_options: Option<AzureDevOpsBuildQueueOptions>,
    pub queue_position: Option<i32>,
    pub reason: Option<AzureDevOpsBuildReason>,
    pub repository: Option<AzureDevOpsBuildRepository>,
    pub requested_by: Option<AzureDevOpsIdentityReference>,
    pub requested_for: Option<AzureDevOpsIdentityReference>,
    pub tags: Option<Vec<String>>,
    #[facet(sensitive)]
    pub template_parameters: Option<BTreeMap<String, ArbitraryJson>>,
    /// Source-provider-specific information is an open dictionary.
    pub trigger_info: Option<BTreeMap<String, ArbitraryJson>>,
    pub triggered_by_build: Option<Box<AzureDevOpsBuild>>,
    pub uri: Option<String>,
    pub validation_results: Option<Vec<AzureDevOpsBuildRequestValidation>>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuild);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuild);
