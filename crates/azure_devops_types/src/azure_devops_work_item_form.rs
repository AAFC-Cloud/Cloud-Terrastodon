use crate::AzureDevOpsProcessWorkItemField;
use crate::AzureDevOpsProcessWorkItemType;
use arbitrary::Arbitrary;
use facet::Facet;

/// A form definition and the constraints for its editable fields.
/// Both records come from the [Work Item Tracking Process API](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct AzureDevOpsWorkItemForm {
    pub work_item_type: AzureDevOpsProcessWorkItemType,
    pub fields: Vec<AzureDevOpsProcessWorkItemField>,
    /// The type's icon as returned by the [work item icon API](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-item-icons/get?view=azure-devops-rest-7.1).
    pub icon_svg: Option<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemForm);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemForm);
