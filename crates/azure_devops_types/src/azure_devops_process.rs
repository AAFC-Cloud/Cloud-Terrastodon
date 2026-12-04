use crate::AzureDevOpsProcessId;
use crate::AzureDevOpsProcessProjectReference;
use arbitrary::Arbitrary;
use facet::Facet;

/// An Azure DevOps [process](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/processes/list?view=azure-devops-rest-7.1#processinfo).
/// The project list is present when requested through the projects expansion.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsProcess {
    pub type_id: AzureDevOpsProcessId,
    pub name: String,
    pub description: Option<String>,
    pub reference_name: Option<String>,
    pub customization_type: Option<String>,
    pub parent_process_type_id: Option<AzureDevOpsProcessId>,
    pub is_default: Option<bool>,
    pub is_enabled: Option<bool>,
    pub projects: Option<Vec<AzureDevOpsProcessProjectReference>>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProcess);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsProcess);
