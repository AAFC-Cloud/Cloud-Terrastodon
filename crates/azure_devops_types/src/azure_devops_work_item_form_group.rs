use crate::AzureDevOpsWorkItemFormContribution;
use crate::AzureDevOpsWorkItemFormControl;
use arbitrary::Arbitrary;
use facet::Facet;

/// A group of controls on a [work item form page](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#group).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormGroup {
    pub id: String,
    pub label: String,
    pub order: Option<i32>,
    pub height: Option<i32>,
    pub visible: Option<bool>,
    pub inherited: Option<bool>,
    pub overridden: Option<bool>,
    pub is_contribution: Option<bool>,
    pub contribution: Option<AzureDevOpsWorkItemFormContribution>,
    #[facet(default)]
    pub controls: Vec<AzureDevOpsWorkItemFormControl>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormGroup);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormGroup);
