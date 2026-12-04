use crate::AzureDevOpsWorkItemFormLayout;
use crate::AzureDevOpsWorkItemType;
use arbitrary::Arbitrary;
use facet::Facet;

/// The [type definition](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/work-item-types/list?view=azure-devops-rest-7.1#processworkitemtype)
/// requested with layout expansion. States and behaviors are separate expansions.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsProcessWorkItemType {
    pub name: AzureDevOpsWorkItemType,
    pub reference_name: AzureDevOpsWorkItemType,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub customization: Option<String>,
    pub inherits: Option<AzureDevOpsWorkItemType>,
    pub is_disabled: Option<bool>,
    pub layout: Option<AzureDevOpsWorkItemFormLayout>,
    pub url: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProcessWorkItemType);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsProcessWorkItemType);
