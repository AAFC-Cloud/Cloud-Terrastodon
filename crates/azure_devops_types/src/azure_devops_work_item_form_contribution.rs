use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::ArbitraryJson;
use facet::Facet;
use std::collections::BTreeMap;

/// Metadata for an extension's [work item form contribution](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#witcontribution).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormContribution {
    pub contribution_id: String,
    pub height: Option<i32>,
    pub show_on_deleted_work_item: Option<bool>,
    pub inputs: Option<BTreeMap<String, ArbitraryJson>>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormContribution);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormContribution);
