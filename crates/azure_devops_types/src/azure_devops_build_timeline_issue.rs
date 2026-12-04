use crate::AzureDevOpsBuildTimelineIssueType;
use arbitrary::Arbitrary;
use facet::Facet;
use std::collections::BTreeMap;

/// A warning or error reported by a build timeline record.
/// [Azure DevOps Timeline Issue 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#issue)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildTimelineIssue {
    pub r#type: AzureDevOpsBuildTimelineIssueType,
    pub category: Option<String>,
    pub message: String,
    /// An open dictionary of agent-provided issue metadata.
    pub data: Option<BTreeMap<String, String>>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineIssue);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineIssue);
