use crate::AzureDevOpsWorkItemFieldName;
use crate::AzureDevOpsWorkItemFieldType;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::ArbitraryJson;
use facet::Facet;

/// A [process work item field](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/fields/list?view=azure-devops-rest-7.1#processworkitemtypefield).
/// Allowed and default values use the JSON representation of the field's declared type.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsProcessWorkItemField {
    pub reference_name: AzureDevOpsWorkItemFieldName,
    pub name: String,
    #[facet(rename = "type")]
    pub field_type: AzureDevOpsWorkItemFieldType,
    pub description: Option<String>,
    pub customization: Option<String>,
    pub allow_groups: Option<bool>,
    pub allowed_values: Option<Vec<ArbitraryJson>>,
    pub default_value: Option<ArbitraryJson>,
    pub is_locked: Option<bool>,
    pub read_only: Option<bool>,
    pub required: Option<bool>,
    pub url: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProcessWorkItemField);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsProcessWorkItemField);
