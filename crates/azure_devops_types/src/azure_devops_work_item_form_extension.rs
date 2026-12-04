use arbitrary::Arbitrary;
use facet::Facet;

/// A [form layout extension](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#extension).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormExtension {
    pub id: String,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormExtension);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormExtension);
