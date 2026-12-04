use crate::AzureDevOpsWorkItemFormGroup;
use arbitrary::Arbitrary;
use facet::Facet;

/// A column of groups on a [work item form page](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#section).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormSection {
    pub id: String,
    pub overridden: Option<bool>,
    #[facet(default)]
    pub groups: Vec<AzureDevOpsWorkItemFormGroup>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormSection);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormSection);
