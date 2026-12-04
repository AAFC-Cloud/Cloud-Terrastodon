use crate::AzureDevOpsWorkItemFormContribution;
use crate::AzureDevOpsWorkItemFormSection;
use arbitrary::Arbitrary;
use facet::Facet;

/// A page of a [work item form](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#page).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormPage {
    pub id: String,
    pub label: String,
    pub page_type: Option<String>,
    pub order: Option<i32>,
    pub visible: Option<bool>,
    pub inherited: Option<bool>,
    pub overridden: Option<bool>,
    pub locked: Option<bool>,
    pub is_contribution: Option<bool>,
    pub contribution: Option<AzureDevOpsWorkItemFormContribution>,
    #[facet(default)]
    pub sections: Vec<AzureDevOpsWorkItemFormSection>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormPage);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormPage);
