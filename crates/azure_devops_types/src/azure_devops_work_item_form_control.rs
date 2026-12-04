use crate::AzureDevOpsWorkItemFormContribution;
use arbitrary::Arbitrary;
use facet::Facet;

/// A field or an extension [control on a work item form](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#control).
/// Only field controls have an ID that also appears in the field definitions.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormControl {
    pub id: Option<String>,
    pub label: Option<String>,
    pub control_type: Option<String>,
    pub order: Option<i32>,
    pub height: Option<i32>,
    pub visible: Option<bool>,
    pub read_only: Option<bool>,
    pub inherited: Option<bool>,
    pub overridden: Option<bool>,
    pub is_contribution: Option<bool>,
    pub contribution: Option<AzureDevOpsWorkItemFormContribution>,
    pub metadata: Option<String>,
    pub watermark: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormControl);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormControl);
