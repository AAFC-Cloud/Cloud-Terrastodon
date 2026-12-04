use crate::AzureDevOpsWorkItemFormControl;
use crate::AzureDevOpsWorkItemFormExtension;
use crate::AzureDevOpsWorkItemFormPage;
use arbitrary::Arbitrary;
use facet::Facet;

/// An inherited process [form layout](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/layout/get?view=azure-devops-rest-7.1#formlayout).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsWorkItemFormLayout {
    pub pages: Vec<AzureDevOpsWorkItemFormPage>,
    pub system_controls: Vec<AzureDevOpsWorkItemFormControl>,
    pub extensions: Option<Vec<AzureDevOpsWorkItemFormExtension>>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFormLayout);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemFormLayout);
